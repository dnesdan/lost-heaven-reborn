#![forbid(unsafe_code)]
//! Day 2 VC6 Parity Port — Airplane, CrashObj, PublicPhysics & PhThing (`Game.exe`).
//!
//! Faithful pure-std behavioral ports of all 27 missing VC6-matched functions across:
//! - `game/vehicles/C_airplane.cpp` (10 functions):
//!   - `C_airplane::SaveData` (`0x00409580`, RVA `0x9580`)
//!   - `C_airplane::LoadData` (`0x004097c0`, RVA `0x97c0`)
//!   - `C_airplane::DuplicateFrom` (`0x00409a40`, RVA `0x9a40`)
//!   - `C_airplane::GameInit` (`0x00409b00`, RVA `0x9b00`)
//!   - `C_airplane::GameDone` (`0x0040a800`, RVA `0xa800`)
//!   - `C_airplane::AI` (`0x0040bc10`, RVA `0xbc10`)
//!   - `C_airplane::Update` (`0x0040bec0`, RVA `0xbec0`)
//!   - `C_airplane::Hit` (`0x0040c880`, RVA `0xc880`)
//!   - `C_airplane::SaveGameSave` (`0x0040d700`, RVA `0xd700`)
//!   - `C_airplane::SaveGameLoad` (`0x0040d830`, RVA `0xd830`)
//! - `game/actors/C_crash_obj.cpp` (7 functions) & `game/actors/C_crash_obj.h` (1 function):
//!   - `C_crash_obj::AI` (`0x00431be0`, RVA `0x31be0`)
//!   - `C_crash_obj::SaveGameGetSize` (`0x004320a0`, RVA `0x320a0`)
//!   - `C_crash_obj::SaveGameSave` (`0x004320b0`, RVA `0x320b0`)
//!   - `C_crash_obj::SaveGameLoad` (`0x004320d0`, RVA `0x320d0`)
//!   - `C_crash_obj::GameInit` (`0x00432460`, RVA `0x32460`)
//!   - `C_crash_obj::Collision` (`0x004324c0`, RVA `0x324c0`)
//!   - `C_crash_obj::Hit` (`0x004325f0`, RVA `0x325f0`)
//!   - `C_crash_obj::GetMaterialID` (`0x00432870`, RVA `0x32870`)
//! - `game/actors/C_public_physics.cpp` (6 functions):
//!   - `C_public_physics::Update` (`0x00432090`, RVA `0x32090`)
//!   - `C_public_physics::AI` (`0x00443650`, RVA `0x43650`)
//!   - `C_public_physics::Init` (`0x00443850`, RVA `0x43850`)
//!   - `C_public_physics::GameInit` (`0x0047c3f0`, RVA `0x7c3f0`)
//!   - `C_public_physics::Collision` (`0x0047c4f0`, RVA `0x7c4f0`)
//!   - `C_public_physics::Hit` (`0x0047c500`, RVA `0x7c500`)
//! - `game/actors/C_PhThings.cpp` (3 functions):
//!   - `C_PhThing::SaveGameGetSize` (`0x004603b0`, RVA `0x603b0`)
//!   - `C_PhThing::SaveGameSave` (`0x004603c0`, RVA `0x603c0`)
//!   - `C_PhThing::SaveGameLoad` (`0x004605a0`, RVA `0x605a0`)

use std::f32::consts::{PI, TAU};
use std::ops::{Add, AddAssign, DivAssign, Mul, MulAssign, Neg, Sub, SubAssign};

// ============================================================================
// Constants (exact Game.exe / LS3DF / mafia-re VC6 values)
// ============================================================================

/// Engine zero tolerance (`MRG_ZERO` in `ls3df.h`).
pub const MRG_ZERO: f32 = 1.0e-8;

/// Quaternion near-unity threshold (`QUAT_ONE_LIMIT` in `I3d_math.cpp`).
const QUAT_ONE_LIMIT: f32 = 1.0 - MRG_ZERO;

/// Slerp linear fallback threshold (`DELTA` in `I3d_math.cpp`).
const SLERP_DELTA: f32 = 0.0001;

// Actor type IDs (`C_actor.h:16-55`)
pub const ACTOR_ACTOR: i32 = 1;
pub const ACTOR_PLAYER: i32 = 2;
pub const ACTOR_HUMAN: i32 = 3;
pub const ACTOR_CAR: i32 = 4;
pub const ACTOR_AIRPLANE: i32 = 0x16;
pub const ACTOR_CRASH_OBJ: i32 = 0x1a;
pub const ACTOR_ENTITY: i32 = 0x1b;
pub const ACTOR_PUBLIC_PHYSICS: i32 = 0x20;
pub const ACTOR_ACTOR_SHOT: i32 = 0x21;

// Actor states (`C_actor.h:65-67`)
pub const ACTSTATE_ACTIVE: i32 = 0;
pub const ACTSTATE_INACTIVE: i32 = 1;
pub const ACTSTATE_NONE: i32 = 2;

// Actor cutscene flags (`C_actor.h:90-94`)
pub const ACTF_CUTSCENE_PLAYED: u32 = 0x1;
pub const ACTF_CUTSCENE_PLAY: u32 = 0x4;

// Hit types (`C_actor.h:76-85`)
pub const HIT_SHOT: i32 = 0;
pub const HIT_STROKE: i32 = 1;
pub const HIT_EXPLOSION: i32 = 2;
pub const HIT_AIRPLANE: i32 = 7;

// Frame types (`I3d_common.h`)
pub const FRAME_VISUAL: u32 = 1;
pub const FRAME_DUMMY: u32 = 6;
pub const FRAME_SECTOR: u32 = 7;
pub const FRAME_MODEL: u32 = 9;

// Options levels (`common/settings.h:22-26`)
pub const OPTION_LOW: i32 = 0;
pub const OPTION_MEDIUM: i32 = 1;
pub const OPTION_HIGH: i32 = 2;

// Collision object types and flags (`g_colls.h`)
pub const DYNCOLL_OBB: u32 = 0x40;
pub const DYNCOLL_SPHERE: u32 = 0x42;
pub const DYNCOLL_DYNAMIC: u32 = 0x40;
pub const DYNCOLLF_LOWER: u32 = 0x1;
pub const DYNCOLLF_UPPER: u32 = 0x2;
pub const DYNCOLLF_PHTHING: u32 = 0x800;
pub const COLF_ALL: u32 = 0xffff_ffff;

// Web path connection flags (`pathweb.h`)
pub const WEBF_ONEWAY: u16 = 0x80;

// HUD indicator flags (`g_indicators.h:61`)
pub const INDF_REFULLING: u32 = 0x40000;

// Explosion sound ID (`game.h:119`)
pub const SOUND_EXPLOSION: i32 = 0x12;

// Actor savegame constants (`C_actor.h:154-169`)
pub const ACTOR_SAVEGAME_VERSION: u8 = 3;
pub const ACTOR_SAVEGAME_SIZE: usize = 13;

// Airplane constants (`C_airplane.h`)
pub const AIRPLANE_STATE_NONE: i32 = 0;
pub const AIRPLANE_STATE_STANDING: i32 = 1;
pub const AIRPLANE_STATE_FLYING: i32 = 2;
pub const AIRPLANE_DATA_VERSION: u8 = 1;
pub const AIRPLANE_SAVEGAME_VERSION: u8 = 2;
pub const AIRPLANE_SAVEGAME_SIZE: usize = 0x7c;
pub const AIRPLANE_SOUNDS: usize = 3;
pub const AIRPLANE_PARTS: usize = 4;
pub const AIRPLANE_SOUND_IDLE: i32 = 0;
pub const AIRPLANE_SOUND_TAKEOFF: i32 = 1;
pub const AIRPLANE_SOUND_FLIGHT: i32 = 2;
pub const AIRPLANE_SNDID_IDLE: i32 = 0x82;
pub const AIRPLANE_SNDID_TAKEOFF: i32 = 0x83;
pub const AIRPLANE_SNDID_FLIGHT: i32 = 0x84;
pub const AIRPLANE_PARTICLE_DAMAGED: i32 = 9;
pub const AIRPLANE_PARTICLE_DESTROYED: i32 = 6;
pub const AIRPLANE_SMOKE_NONE: i32 = 0;
pub const AIRPLANE_SMOKE_DAMAGED: i32 = 1;
pub const AIRPLANE_SMOKE_DESTROYED: i32 = 2;

// Crash object flags (`C_crash_obj.h:11-19`)
pub const CRASHF_HEALTH: u32 = 0x1;
pub const CRASHF_GLASS: u32 = 0x2;
pub const CRASHF_DEBRIS: u32 = 0x4;
pub const CRASHF_FIRE: u32 = 0x8;
pub const CRASHF_SPARKS: u32 = 0x10;
pub const CRASHF_EXPLODE: u32 = 0x20;
pub const CRASHF_MODEL: u32 = 0x40;
pub const CRASHF_PARTICLE: u32 = 0x80;
pub const CRASHF_DESTROY: u32 = 0x8000;

// Public physics spawned limit (`C_public_physics.h:7`)
pub const MAX_SPAWNED_THINGS: usize = 30;

// PhThing constants (`C_PhThings.h`, `C_PhThings.cpp`)
pub const PHTHING_WHEEL: i32 = 1;
pub const PHTHING_BOX: i32 = 2;
pub const PHTHING_BOX_POINTS: usize = 14;
pub const PHTHING_SAVEGAME_VERSION: u16 = 4;
pub const PHTHING_SAVEGAME_SIZE: usize = 0xd3;
pub const PHTHING_MAX_TICK: u32 = 83;
pub const PHTHING_REST_STILL_TIME: u32 = 4000;
pub const PHTHING_HIT_SOUND_TIME: u32 = 150;
const MAX_PHYSICS_SUBSTEPS: usize = 256;

// Opaque handle types for safe pure-std world integration
pub type ActorId = u32;
pub type FrameId = u32;
pub type SoundId = u32;
pub type CollId = u32;

// ============================================================================
// Pure-Std Math Types (matching LS3DF `I3d_math.h` / `I3d_math.cpp`)
// ============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Vec2 {
    pub x: f32,
    pub y: f32,
}

impl Vec2 {
    pub const fn new(x: f32, y: f32) -> Self {
        Self { x, y }
    }

    pub fn dot(self, other: Self) -> f32 {
        self.x * other.x + self.y * other.y
    }

    pub fn magnitude(self) -> f32 {
        (self.x * self.x + self.y * self.y).sqrt()
    }

    pub fn normalize(&mut self) {
        let len = self.magnitude();
        if len > MRG_ZERO {
            self.x /= len;
            self.y /= len;
        }
    }

    /// Signed distance from `self` to line `(p, dir)` (`S_vector2::DistanceToLine`, `0x402570`).
    pub fn distance_to_line(self, p: Self, dir: Self) -> f32 {
        let mut n = Self::new(-dir.y, dir.x);
        n.normalize();
        self.dot(n) - p.dot(n)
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

    pub const fn new(x: f32, y: f32, z: f32) -> Self {
        Self { x, y, z }
    }

    pub fn dot(self, other: Self) -> f32 {
        self.x * other.x + self.y * other.y + self.z * other.z
    }

    pub fn cross(self, other: Self) -> Self {
        Self {
            x: self.y * other.z - self.z * other.y,
            y: self.z * other.x - self.x * other.z,
            z: self.x * other.y - self.y * other.x,
        }
    }

    pub fn mul_component(self, other: Self) -> Self {
        Self {
            x: self.x * other.x,
            y: self.y * other.y,
            z: self.z * other.z,
        }
    }

    pub fn magnitude2(self) -> f32 {
        self.x * self.x + self.y * self.y + self.z * self.z
    }

    /// LS3DF `S_vector::Magnitude` (`I3d_math.h`).
    pub fn magnitude(self) -> f32 {
        let sq = self.magnitude2();
        if sq < MRG_ZERO {
            return 0.0;
        }
        if (sq - 1.0).abs() < MRG_ZERO {
            return 1.0;
        }
        sq.sqrt()
    }

    /// LS3DF `S_vector::MagnitudeXZY` (`I3d_math.h`).
    pub fn magnitude_xzy(self) -> f32 {
        let sq = (self.x * self.x + self.z * self.z) + self.y * self.y;
        if sq < MRG_ZERO {
            return 0.0;
        }
        if (sq - 1.0).abs() < MRG_ZERO {
            return 1.0;
        }
        sq.sqrt()
    }

    /// LS3DF `S_vector::Normalize` (`I3d_math.h`).
    pub fn normalize(&mut self) {
        let sq = self.magnitude2();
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

    /// LS3DF `S_vector::AngleTo` (`I3d_math.cpp`).
    pub fn angle_to(self, other: Self) -> f32 {
        let denom = self.magnitude() * other.magnitude();
        if denom < MRG_ZERO {
            return 0.0;
        }
        (self.dot(other) / denom).clamp(-1.0, 1.0).acos()
    }

    /// Affine row-vector transform `self * m` (`S_vector::operator*(const S_matrix &)`).
    pub fn mul_mat4(self, m: &Mat4) -> Self {
        Self {
            x: self.x * m.m[0][0] + self.y * m.m[1][0] + self.z * m.m[2][0] + m.m[3][0],
            y: self.x * m.m[0][1] + self.y * m.m[1][1] + self.z * m.m[2][1] + m.m[3][1],
            z: self.x * m.m[0][2] + self.y * m.m[1][2] + self.z * m.m[2][2] + m.m[3][2],
        }
    }

    /// Rotation-only row-vector transform (`S_vector::RotateByMatrix`).
    pub fn rotate_by_mat4(self, m: &Mat4) -> Self {
        Self {
            x: self.x * m.m[0][0] + self.y * m.m[1][0] + self.z * m.m[2][0],
            y: self.x * m.m[0][1] + self.y * m.m[1][1] + self.z * m.m[2][1],
            z: self.x * m.m[0][2] + self.y * m.m[1][2] + self.z * m.m[2][2],
        }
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

impl DivAssign<f32> for Vec3 {
    fn div_assign(&mut self, rhs: f32) {
        if rhs.abs() >= MRG_ZERO {
            let inv = 1.0 / rhs;
            self.x *= inv;
            self.y *= inv;
            self.z *= inv;
        }
    }
}

impl Neg for Vec3 {
    type Output = Self;
    fn neg(self) -> Self {
        Self::new(-self.x, -self.y, -self.z)
    }
}

/// LS3DF quaternion (`S_quat`: scalar `s` first, vector `v` second).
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

    /// LS3DF `S_quat::Make(const S_vector &axis, float angle)` (`I3d_math.cpp:1079`).
    pub fn make_axis_angle(axis: Vec3, angle: f32) -> Self {
        let half = angle * 0.5;
        let mut q = Self {
            s: half.cos(),
            v: axis * half.sin(),
        };
        let sq = q.v.x * q.v.x + q.v.y * q.v.y + q.v.z * q.v.z + q.s * q.s;
        if (sq - 1.0).abs() < MRG_ZERO {
            return q;
        }
        if sq < MRG_ZERO {
            return Self::IDENTITY;
        }
        let inv = 1.0 / sq.sqrt();
        q.v *= inv;
        q.s *= inv;
        q
    }

    /// LS3DF `S_quat::RotationMatrix()` (`I3d_math.cpp:1022`).
    pub fn rotation_matrix(self) -> Mat4 {
        if self.s.abs() >= 1.0 {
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

    /// LS3DF `S_quat::Slerp(q, t, shorten)` (`I3d_math.cpp:1221`, always takes shorter arc).
    pub fn slerp(self, q: Self, t: f32) -> Self {
        let mut cosom = self.v.x * q.v.x + self.v.y * q.v.y + self.v.z * q.v.z + self.s * q.s;
        let (tx, ty, tz, ts) = if cosom < 0.0 {
            cosom = -cosom;
            (-q.v.x, -q.v.y, -q.v.z, -q.s)
        } else {
            (q.v.x, q.v.y, q.v.z, q.s)
        };
        let (scale0, scale1) = if (1.0 - cosom) > SLERP_DELTA {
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
            s: scale0 * self.s + scale1 * ts,
            v: Vec3::new(
                scale0 * self.v.x + scale1 * tx,
                scale0 * self.v.y + scale1 * ty,
                scale0 * self.v.z + scale1 * tz,
            ),
        }
    }

    /// LS3DF `S_quat::Make(const S_matrix &m)` (`I3d_math.cpp:1100`).
    pub fn from_matrix(m: &Mat4) -> Self {
        let scale = m.scale();
        if scale.x + scale.y + scale.z < MRG_ZERO {
            return Self::IDENTITY;
        }
        if scale.x * scale.y * scale.z < MRG_ZERO {
            let mut mm = *m;
            if scale.x < MRG_ZERO {
                let mut r0 = m.row(1).cross(m.row(2));
                if r0.magnitude() < MRG_ZERO {
                    r0 = Vec3::UNIT_X;
                }
                mm.set_row(0, r0);
            }
            if scale.y < MRG_ZERO {
                let mut r1 = m.row(0).cross(m.row(2));
                if r1.magnitude() < MRG_ZERO {
                    r1 = Vec3::UNIT_Y;
                }
                mm.set_row(1, r1);
            }
            if scale.z < MRG_ZERO {
                let mut r2 = m.row(0).cross(m.row(1));
                if r2.magnitude() < MRG_ZERO {
                    r2 = Vec3::UNIT_Z;
                }
                mm.set_row(2, r2);
            }
            let s2 = mm.scale();
            if s2.x * s2.y * s2.z < MRG_ZERO {
                return Self::IDENTITY;
            }
            return Self::from_matrix_nondegenerate(&mm, s2);
        }
        Self::from_matrix_nondegenerate(m, scale)
    }

    fn from_matrix_nondegenerate(m: &Mat4, scale: Vec3) -> Self {
        let inv_x = 1.0 / scale.x;
        let inv_y = 1.0 / scale.y;
        let y_axis = Vec3::new(m.m[1][0] * inv_y, m.m[1][1] * inv_y, m.m[1][2] * inv_y);
        let diag = y_axis + Vec3::new(m.m[0][0] * inv_x, m.m[0][1] * inv_x, m.m[0][2] * inv_x);
        let q1 = if y_axis.y.abs() >= QUAT_ONE_LIMIT {
            if y_axis.y > 0.0 {
                Self::new(1.0, 0.0, 0.0, 0.0)
            } else {
                Self::new(0.0, 0.0, 0.0, 1.0)
            }
        } else {
            let axis1 = Vec3::new(y_axis.z, 0.0, -y_axis.x).normalized();
            Self::make_axis_angle(-axis1, y_axis.y.clamp(-1.0, 1.0).acos())
        };
        let rot = if q1.s.abs() >= 1.0 {
            Vec3::new(1.0, 1.0, 0.0)
        } else {
            let rm = q1.rotation_matrix();
            rm.row(0) + rm.row(1)
        };
        let d1 = rot - y_axis;
        let d2 = diag - y_axis;
        let d = d1.dot(d2);
        let q2 = if d.abs() >= QUAT_ONE_LIMIT {
            let normal = y_axis.cross(d1);
            let angle = if d > 0.0 { 0.0 } else { PI };
            if normal.dot(diag) > 0.0 {
                Self::make_axis_angle(-y_axis, angle)
            } else {
                Self::make_axis_angle(y_axis, angle)
            }
        } else {
            let axis2 = d1.cross(d2).normalized();
            Self::make_axis_angle(-axis2, d.clamp(-1.0, 1.0).acos())
        };
        q1 * q2
    }

    /// LS3DF `S_quat::SetDir(dir, roll)` (`I3d_math.cpp:1203`).
    pub fn from_dir(dir: Vec3, roll: f32) -> Self {
        let mut m = Mat4::from_dir(dir);
        if roll.abs() > MRG_ZERO {
            m = Mat4::rotate_z(roll).mul_affine(&m);
        }
        Self::from_matrix(&m)
    }
}

impl Mul for Quat {
    type Output = Self;
    fn mul(self, rhs: Self) -> Self {
        Self {
            s: self.s * rhs.s - self.v.dot(rhs.v),
            v: rhs.v * self.s + self.v * rhs.s + self.v.cross(rhs.v),
        }
    }
}

/// Row-major 4x4 affine matrix matching LS3DF `S_matrix`.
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

    pub const fn row(&self, idx: usize) -> Vec3 {
        Vec3::new(self.m[idx][0], self.m[idx][1], self.m[idx][2])
    }

    pub fn set_row(&mut self, idx: usize, v: Vec3) {
        self.m[idx][0] = v.x;
        self.m[idx][1] = v.y;
        self.m[idx][2] = v.z;
    }

    pub fn zero_translation(&mut self) {
        self.m[3][0] = 0.0;
        self.m[3][1] = 0.0;
        self.m[3][2] = 0.0;
    }

    pub fn scale(&self) -> Vec3 {
        Vec3::new(
            self.row(0).magnitude(),
            self.row(1).magnitude(),
            self.row(2).magnitude(),
        )
    }

    pub fn from_pos_rot(pos: Vec3, rot: Quat) -> Self {
        let mut mat = rot.rotation_matrix();
        mat.set_row(3, pos);
        mat
    }

    /// LS3DF `RotateZMatrix(angle)` (`I3d_math.cpp:89`).
    pub fn rotate_z(angle: f32) -> Self {
        let mut mat = Self::IDENTITY;
        let c = angle.cos();
        let s = angle.sin();
        mat.m[0][0] = c;
        mat.m[0][1] = s;
        mat.m[1][0] = -s;
        mat.m[1][1] = c;
        mat
    }

    /// LS3DF `S_matrix::SetDir(dir)` (`I3d_math.cpp:660`).
    pub fn from_dir(dir: Vec3) -> Self {
        let mut mat = Self::IDENTITY;
        mat.set_row(2, dir.normalized());
        let sq = dir.z * dir.z + dir.x * dir.x;
        if sq > MRG_ZERO {
            if (sq - 1.0).abs() < MRG_ZERO {
                mat.m[0][0] = dir.z;
                mat.m[0][2] = -dir.x;
            } else {
                let inv = 1.0 / sq.sqrt();
                mat.m[0][0] = dir.z * inv;
                mat.m[0][2] = -(dir.x * inv);
            }
        }
        if dir.z.abs() + dir.x.abs() > MRG_ZERO {
            mat.set_row(0, Vec3::new(dir.z, 0.0, -dir.x).normalized());
        }
        let up = -(mat.row(0).cross(dir));
        mat.set_row(1, up);
        mat
    }

    /// Affine matrix multiplication `self * rhs` (`S_matrix::Make`).
    pub fn mul_affine(&self, rhs: &Self) -> Self {
        let mut out = Self::IDENTITY;
        for i in 0..3 {
            for j in 0..3 {
                out.m[i][j] = self.m[i][0] * rhs.m[0][j]
                    + self.m[i][1] * rhs.m[1][j]
                    + self.m[i][2] * rhs.m[2][j];
            }
            out.m[i][3] = 0.0;
        }
        for j in 0..3 {
            out.m[3][j] = self.m[3][0] * rhs.m[0][j]
                + self.m[3][1] * rhs.m[1][j]
                + self.m[3][2] * rhs.m[2][j]
                + rhs.m[3][j];
        }
        out.m[3][3] = 1.0;
        out
    }

    /// LS3DF `S_matrix::Inverse` (`I3d_math.cpp:251`), returning identity if singular.
    pub fn invert(&mut self) -> bool {
        let mat = *self;
        let c00 = mat.m[1][1] * mat.m[2][2] - mat.m[2][1] * mat.m[1][2];
        let c10 = mat.m[2][2] * mat.m[1][0] - mat.m[2][0] * mat.m[1][2];
        let c20 = mat.m[2][1] * mat.m[1][0] - mat.m[1][1] * mat.m[2][0];
        let det = mat.m[0][0] * c00 - c10 * mat.m[0][1] + c20 * mat.m[0][2];
        if det.abs() < MRG_ZERO {
            *self = Self::IDENTITY;
            return false;
        }
        let inv = 1.0 / det;
        self.m[0][0] = inv * c00;
        self.m[0][1] = -(mat.m[2][2] * mat.m[0][1] - mat.m[2][1] * mat.m[0][2]) * inv;
        self.m[0][2] = (mat.m[1][2] * mat.m[0][1] - mat.m[0][2] * mat.m[1][1]) * inv;
        self.m[0][3] = 0.0;
        self.m[1][0] = -inv * c10;
        self.m[1][1] = (mat.m[0][0] * mat.m[2][2] - mat.m[0][2] * mat.m[2][0]) * inv;
        self.m[1][2] = -(mat.m[0][0] * mat.m[1][2] - mat.m[0][2] * mat.m[1][0]) * inv;
        self.m[1][3] = 0.0;
        self.m[2][0] = inv * c20;
        self.m[2][1] = -(mat.m[2][1] * mat.m[0][0] - mat.m[2][0] * mat.m[0][1]) * inv;
        self.m[2][2] = (mat.m[1][1] * mat.m[0][0] - mat.m[1][0] * mat.m[0][1]) * inv;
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

// ============================================================================
// Pure-Std Little-Endian Binary Serialization Helpers
// ============================================================================

/// Little-endian chunk writer matching `C_chunk::Write`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ChunkWriter {
    pub data: Vec<u8>,
}

impl ChunkWriter {
    pub fn new() -> Self {
        Self { data: Vec::new() }
    }

    pub fn write_u8(&mut self, v: u8) {
        self.data.push(v);
    }

    pub fn write_i32(&mut self, v: i32) {
        self.data.extend_from_slice(&v.to_le_bytes());
    }

    pub fn write_f32(&mut self, v: f32) {
        self.data.extend_from_slice(&v.to_le_bytes());
    }
}

/// Little-endian chunk reader matching `C_chunk::Read`.
#[derive(Debug, Clone)]
pub struct ChunkReader<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> ChunkReader<'a> {
    pub const fn new(data: &'a [u8]) -> Self {
        Self { data, pos: 0 }
    }

    pub const fn position(&self) -> usize {
        self.pos
    }

    pub fn read_u8(&mut self) -> Option<u8> {
        let b = *self.data.get(self.pos)?;
        self.pos += 1;
        Some(b)
    }

    pub fn read_i32(&mut self) -> Option<i32> {
        let slice = self.data.get(self.pos..self.pos + 4)?;
        let bytes = [slice[0], slice[1], slice[2], slice[3]];
        self.pos += 4;
        Some(i32::from_le_bytes(bytes))
    }

    pub fn read_f32(&mut self) -> Option<f32> {
        let slice = self.data.get(self.pos..self.pos + 4)?;
        let bytes = [slice[0], slice[1], slice[2], slice[3]];
        self.pos += 4;
        Some(f32::from_le_bytes(bytes))
    }
}

fn write_bytes_at(buf: &mut [u8], offset: usize, src: &[u8]) -> bool {
    let Some(dst) = buf.get_mut(offset..offset + src.len()) else {
        return false;
    };
    dst.copy_from_slice(src);
    true
}

fn write_u8_at(buf: &mut [u8], offset: usize, v: u8) -> bool {
    write_bytes_at(buf, offset, &[v])
}

fn write_u16_at(buf: &mut [u8], offset: usize, v: u16) -> bool {
    write_bytes_at(buf, offset, &v.to_le_bytes())
}

fn write_i32_at(buf: &mut [u8], offset: usize, v: i32) -> bool {
    write_bytes_at(buf, offset, &v.to_le_bytes())
}

fn write_f32_at(buf: &mut [u8], offset: usize, v: f32) -> bool {
    write_bytes_at(buf, offset, &v.to_le_bytes())
}

fn write_vec3_at(buf: &mut [u8], offset: usize, v: Vec3) -> bool {
    write_f32_at(buf, offset, v.x)
        && write_f32_at(buf, offset + 4, v.y)
        && write_f32_at(buf, offset + 8, v.z)
}

fn write_quat_at(buf: &mut [u8], offset: usize, q: Quat) -> bool {
    write_f32_at(buf, offset, q.s) && write_vec3_at(buf, offset + 4, q.v)
}

fn read_u8_at(buf: &[u8], offset: usize) -> Option<u8> {
    buf.get(offset).copied()
}

fn read_u16_at(buf: &[u8], offset: usize) -> Option<u16> {
    let s = buf.get(offset..offset + 2)?;
    Some(u16::from_le_bytes([s[0], s[1]]))
}

fn read_i32_at(buf: &[u8], offset: usize) -> Option<i32> {
    let s = buf.get(offset..offset + 4)?;
    Some(i32::from_le_bytes([s[0], s[1], s[2], s[3]]))
}

fn read_f32_at(buf: &[u8], offset: usize) -> Option<f32> {
    let s = buf.get(offset..offset + 4)?;
    Some(f32::from_le_bytes([s[0], s[1], s[2], s[3]]))
}

fn read_vec3_at(buf: &[u8], offset: usize) -> Option<Vec3> {
    Some(Vec3::new(
        read_f32_at(buf, offset)?,
        read_f32_at(buf, offset + 4)?,
        read_f32_at(buf, offset + 8)?,
    ))
}

fn read_quat_at(buf: &[u8], offset: usize) -> Option<Quat> {
    let s = read_f32_at(buf, offset)?;
    let v = read_vec3_at(buf, offset + 4)?;
    Some(Quat { s, v })
}

// ============================================================================
// Shared Behavioral Event & Descriptor Structs (keeping <= 7 args everywhere)
// ============================================================================

/// Dynamic collision object descriptor (`tDynamicCollObject` in `g_colls.h`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct DynamicCollObject {
    pub id: CollId,
    pub coll_type: u32,
    pub frame: Option<FrameId>,
    pub flags: u32,
    pub bsphere: BSphere,
    pub bbox: BBox,
    pub matrix: Option<Mat4>,
    pub inv_matrix: Option<Mat4>,
    pub owner: ActorId,
}

/// Collision callback payload (`C_actor::Collision` arguments).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CollisionEvent {
    pub other: Option<ActorId>,
    pub point: Vec3,
    pub vel: Vec3,
    pub normal: Vec3,
    pub force: f32,
    pub frame: Option<FrameId>,
}

/// Hit callback payload (`C_actor::Hit` arguments).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HitEvent {
    pub hit_type: i32,
    pub dir: Vec3,
    pub pos: Vec3,
    pub normal: Vec3,
    pub force: f32,
    pub attacker: Option<ActorId>,
    pub part: u32,
    pub frame: Option<FrameId>,
}

/// Debris flash burst parameters (`S_FLASH_INIT` in `VE_Debris.h`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FlashInit {
    pub pos: Vec3,
    pub dir: Vec3,
    pub count: u32,
    pub dir_spread: f32,
    pub speed_max: f32,
    pub speed_min: f32,
    pub time_max: f32,
    pub time_min: f32,
}

/// Debris scatter parameters (`VE_Debris::GenerateDebris`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DebrisInit {
    pub pos: Vec3,
    pub count: u32,
    pub scale_min: f32,
    pub scale_max: f32,
    pub speed: f32,
    pub dir: Vec3,
}

/// Particle spawn parameters (`C_effects::CreateParticle`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ParticleSpawn {
    pub particle_id: i32,
    pub pos: Vec3,
    pub dir: Vec3,
    pub flags: u32,
    pub frame: Option<FrameId>,
}

/// Fire spawn parameters (`C_game::NewFire`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FireSpawn {
    pub pos: Vec3,
    pub owner: Option<ActorId>,
    pub duration_ms: u32,
    pub radius: f32,
    pub damage: f32,
    pub sound: bool,
}

/// Explosion spawn parameters (`C_game::NewExplosion`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ExplosionSpawn {
    pub owner: ActorId,
    pub pos: Vec3,
    pub radius: f32,
    pub power: f32,
    pub damage_actors: bool,
    pub big: bool,
    pub sound: bool,
    pub sound_id: i32,
}

/// Recursive crash-actor spawn request (`CreateCrashActors`).
#[derive(Debug, Clone, PartialEq)]
pub struct CrashActorsRequest {
    pub frame: Option<FrameId>,
    pub pos: Vec3,
    pub dir: Vec3,
    pub power: f32,
    pub model_name: String,
    pub numbered: bool,
    pub number: u8,
    pub levels: i32,
    pub all_roots: bool,
    pub physics: bool,
}

/// Web path connection (`C_web_connection`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WebConn {
    pub node: usize,
    pub flags: u16,
}

/// Sphere-sweep collision query (`g_collision::TestSphereB`).
#[derive(Debug, Clone, PartialEq)]
pub struct SphereSweepQuery {
    pub from: Vec3,
    pub disp: Vec3,
    pub radius: f32,
    pub excluded_colls: Vec<CollId>,
    pub flags: u32,
    pub flags2: u32,
}

/// Sphere-sweep collision hit (`g_collision::TestSphereB` result).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SphereSweepHit {
    pub flags: u32,
    pub owner: Option<ActorId>,
    pub owner_type: i32,
    pub owner_frame: Option<FrameId>,
    pub hit_pos: Vec3,
    pub hit_normal: Vec3,
}

/// Snapshot of an active actor for proximity checks in `C_airplane::Update`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ActiveActorInfo {
    pub id: ActorId,
    pub actor_type: i32,
    pub pos: Vec3,
}

// ============================================================================
// World Traits
// ============================================================================

/// Base scene/actor host interface used by `ActorBase`.
pub trait ActorWorld {
    fn frame_is_on(&self, frame: FrameId) -> bool;
    fn frame_set_on(&mut self, frame: FrameId, on: bool);
    fn frame_pos(&self, frame: FrameId) -> Vec3;
    fn frame_set_pos(&mut self, frame: FrameId, pos: Vec3);
    fn frame_rot(&self, frame: FrameId) -> Quat;
    fn frame_set_rot(&mut self, frame: FrameId, rot: Quat);
    fn frame_dir(&self, frame: FrameId) -> Vec3;
    fn frame_set_dir(&mut self, frame: FrameId, dir: Vec3, roll: f32);
    fn frame_world_pos(&self, frame: FrameId) -> Vec3;
    fn frame_world_dir(&self, frame: FrameId) -> Vec3;
    fn frame_world_scale(&self, frame: FrameId) -> Vec3;
    fn frame_matrix(&self, frame: FrameId) -> Mat4;
    fn frame_local_matrix(&self, frame: FrameId) -> Mat4;
    fn frame_update(&mut self, frame: FrameId);
    fn frame_parent(&self, frame: FrameId) -> Option<FrameId>;
    fn frame_link_to(&mut self, frame: FrameId, parent: Option<FrameId>, flags: u32);
    fn frame_type(&self, frame: FrameId) -> u32;
    fn frame_find_child(&self, parent: FrameId, name: &str) -> Option<FrameId>;
    fn frame_bbox(&self, frame: FrameId) -> BBox;
    fn frame_add_ref(&mut self, frame: FrameId);
    fn frame_release(&mut self, frame: FrameId);
    fn debustize_frame(&mut self, frame: FrameId);
    fn primary_sector(&self) -> Option<FrameId>;
    fn set_frame_sector(&mut self, frame: FrameId);
    fn set_frame_sector_pos(&mut self, frame: FrameId, pos: Vec3);
    fn frame_actor(&self, frame: FrameId) -> Option<ActorId>;
    fn set_frame_actor(&mut self, frame: FrameId, actor: Option<ActorId>);
    fn mark_act_state_changed(&mut self);
}

/// Host interface for `C_airplane`.
pub trait AirplaneWorld: ActorWorld {
    fn dyn_insert(&mut self, obj: DynamicCollObject) -> CollId;
    fn dyn_update(&mut self, obj: &DynamicCollObject);
    fn dyn_erase(&mut self, coll_id: CollId);
    fn test_sphere_b(&mut self, query: &SphereSweepQuery) -> Option<SphereSweepHit>;

    fn create_sound(&mut self) -> Option<SoundId>;
    fn sound_construct(&mut self, sound: SoundId, sound_id: i32) -> bool;
    fn sound_release(&mut self, sound: SoundId);
    fn sound_set_on(&mut self, sound: SoundId, on: bool, restart: bool);
    fn sound_is_on(&self, sound: SoundId) -> bool;
    fn sound_set_loop(&mut self, sound: SoundId, looping: bool);
    fn sound_link_to(&mut self, sound: SoundId, frame: FrameId);
    fn sound_add_to_primary_sector(&mut self, sound: SoundId);
    fn sound_delete_from_primary_sector(&mut self, sound: SoundId);
    fn sound_set_volume(&mut self, sound: SoundId, volume: f32);
    fn sound_set_frequency(&mut self, sound: SoundId, freq: f32);
    fn sound_set_velocity(&mut self, sound: SoundId, vel: Vec3);

    fn create_particle(&mut self, spawn: &ParticleSpawn) -> i32;
    fn destroy_particle(&mut self, handle: i32);
    fn game_effects_option(&self) -> i32;
    fn rnd(&mut self, limit: u32) -> u32;
    fn generate_flash(&mut self, init: &FlashInit);

    fn set_refulling_indicator(&mut self, value: f32);
    fn set_indicator_flag(&mut self, flag: u32);
    fn clear_indicator_flag(&mut self, flag: u32);

    fn web_num_nodes(&self) -> usize;
    fn web_node_id(&self, idx: usize) -> Option<i32>;
    fn web_node_pos(&self, idx: usize) -> Option<Vec3>;
    fn web_node_conns(&self, idx: usize) -> Vec<WebConn>;

    fn active_actors(&self) -> Vec<ActiveActorInfo>;
    fn notify_actor_collision(&mut self, target: ActorId, event: &CollisionEvent);
    fn notify_actor_hit(&mut self, target: ActorId, event: &HitEvent);
}

/// Host interface for `C_PhThing`.
pub trait PhysicsWorld: ActorWorld {
    fn dyn_insert(&mut self, obj: DynamicCollObject) -> CollId;
    fn dyn_update(&mut self, obj: &DynamicCollObject);
    fn dyn_erase(&mut self, coll_id: CollId);
    fn create_sound(&mut self) -> Option<SoundId>;
    fn sound_release(&mut self, sound: SoundId);
    fn sound_set_on(&mut self, sound: SoundId, on: bool);
    fn sound_is_playing(&self, sound: SoundId) -> bool;
    fn sound_construct(&mut self, sound: SoundId, sound_id: i32) -> bool;
    fn sound_set_volume(&mut self, sound: SoundId, volume: f32);
    fn sound_set_pos(&mut self, sound: SoundId, pos: Vec3);
    fn sound_link_to_primary_sector(&mut self, sound: SoundId);
    fn material_hit_sound(&self, material_idx: usize, hit_sound: i32) -> Option<i32>;
    fn num_materials(&self) -> usize;
    fn actor_world_pos(&self, actor: ActorId) -> Vec3;
}

/// Host interface for `C_crash_obj`.
pub trait CrashObjWorld: PhysicsWorld {
    fn invalidate_actor(&mut self, actor: ActorId, keep: bool);
    fn remove_temporary_actor(&mut self, actor: ActorId);
    fn new_fire(&mut self, req: &FireSpawn);
    fn new_explosion(&mut self, req: &ExplosionSpawn);
    fn break_glass(&mut self, frame: FrameId, dir: Vec3, sound_name: &str, flag: bool);
    fn rnd(&mut self, limit: u32) -> u32;
    fn generate_flash(&mut self, init: &FlashInit);
    fn generate_debris(&mut self, init: &DebrisInit);
    fn create_crash_actors(&mut self, req: &CrashActorsRequest);
    fn particles_option(&self) -> i32;
    fn create_particle(&mut self, spawn: &ParticleSpawn) -> i32;
}

/// Host interface for `C_public_physics`.
pub trait PublicPhysicsWorld: PhysicsWorld {
    fn game_is_initialized(&self) -> bool;
    fn invalidate_actor(&mut self, actor: ActorId, keep: bool);
    fn remove_temporary_actor(&mut self, actor: ActorId);
}

// ============================================================================
// Base Actor State (`C_actor`, `game/actors/C_actor.cpp`)
// ============================================================================

/// Shared base actor fields and lifecycle/savegame behavior (`C_actor`).
#[derive(Debug, Clone, PartialEq)]
pub struct ActorBase {
    pub id: ActorId,
    pub actor_type: i32,
    pub act_state: i32,
    pub number: i32,
    pub alive: bool,
    pub dead: bool,
    pub not_saved: bool,
    pub net_direct: bool,
    pub act_flags: u32,
    pub pos: Vec3,
    pub dir: Vec3,
    pub frame: Option<FrameId>,
    pub saved_on: bool,
    pub saved_pos: Vec3,
    pub saved_rot: Quat,
    pub saved_parent: Option<FrameId>,
    pub frame_actor_set: bool,
}

impl ActorBase {
    pub fn new(id: ActorId, actor_type: i32) -> Self {
        Self {
            id,
            actor_type,
            act_state: ACTSTATE_ACTIVE,
            number: id as i32,
            alive: true,
            dead: false,
            not_saved: false,
            net_direct: false,
            act_flags: 0,
            pos: Vec3::ZERO,
            dir: Vec3::UNIT_Z,
            frame: None,
            saved_on: true,
            saved_pos: Vec3::ZERO,
            saved_rot: Quat::IDENTITY,
            saved_parent: None,
            frame_actor_set: false,
        }
    }

    /// `C_actor::SetActState` (`0x406da0`): stays in `ACTSTATE_NONE` once entered.
    pub fn set_act_state<W: ActorWorld>(&mut self, state: i32, world: &mut W) {
        if self.act_state == ACTSTATE_NONE || self.act_state == state {
            return;
        }
        world.mark_act_state_changed();
        self.act_state = state;
    }

    /// `C_actor::Init` (`0x405d90` subset needed by physics actors).
    pub fn init<W: ActorWorld>(&mut self, frame: FrameId, world: &mut W) -> bool {
        if world.frame_actor(frame).is_some() {
            return false;
        }
        self.frame = Some(frame);
        true
    }

    /// `C_actor::GameInit` (`0x405fa0`).
    pub fn game_init<W: ActorWorld>(&mut self, world: &mut W) {
        self.act_state = ACTSTATE_ACTIVE;
        self.not_saved = self.actor_type == ACTOR_ACTOR;
        if let Some(frm) = self.frame {
            if world.frame_actor(frm).is_some() {
                self.frame_actor_set = false;
            } else {
                self.frame_actor_set = true;
                world.set_frame_actor(frm, Some(self.id));
            }
            self.saved_on = world.frame_is_on(frm);
            self.saved_pos = world.frame_pos(frm);
            self.saved_rot = world.frame_rot(frm);
            self.saved_parent = world.frame_parent(frm);

            if self.actor_type != ACTOR_ACTOR
                && self.actor_type != ACTOR_ACTOR_SHOT
                && self
                    .saved_parent
                    .is_some_and(|p| world.frame_type(p) == FRAME_SECTOR)
            {
                let wp = world.frame_world_pos(frm);
                world.set_frame_sector_pos(frm, wp);
            }
            if self.actor_type != ACTOR_ACTOR
                && self.actor_type != ACTOR_ACTOR_SHOT
                && world.frame_type(frm) == FRAME_MODEL
            {
                let mut cur = world.frame_parent(frm);
                let mut hops = 0usize;
                while let Some(p) = cur {
                    if world.frame_type(p) == FRAME_SECTOR || hops >= 64 {
                        break;
                    }
                    cur = world.frame_parent(p);
                    hops += 1;
                }
                if let Some(sector) = cur {
                    if world.frame_type(sector) == FRAME_SECTOR && Some(sector) != world.frame_parent(frm)
                    {
                        world.frame_link_to(frm, Some(sector), 1);
                        world.frame_update(frm);
                    }
                }
            }
            self.pos = world.frame_pos(frm);
            self.dir = world.frame_dir(frm);
        } else {
            self.pos = Vec3::ZERO;
            self.dir = Vec3::UNIT_Z;
        }
        self.dead = false;
        self.alive = true;
    }

    /// `C_actor::GameDone` (`0x4063e0`).
    pub fn game_done<W: ActorWorld>(&mut self, world: &mut W) {
        let Some(frm) = self.frame else {
            return;
        };
        world.frame_set_on(frm, true);
        world.frame_link_to(frm, self.saved_parent, 0);
        world.frame_set_pos(frm, self.saved_pos);
        world.frame_set_rot(frm, self.saved_rot);
        world.frame_update(frm);
        world.frame_set_on(frm, self.saved_on);
        if self.frame_actor_set && world.frame_actor(frm).is_some() {
            world.set_frame_actor(frm, None);
        }
    }

    /// `C_actor::SaveGameGetSize` (`0x406770`, non-car actor path: 13 bytes).
    pub const fn save_game_get_size(&self) -> usize {
        ACTOR_SAVEGAME_SIZE
    }

    /// `C_actor::SaveGameSave` (`0x406870`, packed `S_actor_savegame`).
    pub fn save_game_save<W: ActorWorld>(
        &self,
        buf: &mut [u8],
        cursor: &mut usize,
        world: &W,
    ) -> bool {
        let base = *cursor;
        if buf.len() < base + ACTOR_SAVEGAME_SIZE {
            return false;
        }
        let frame_on = self.frame.is_some_and(|frm| world.frame_is_on(frm));
        let ok = write_u8_at(buf, base, ACTOR_SAVEGAME_VERSION)
            && write_u8_at(buf, base + 1, self.act_state as u8)
            && write_i32_at(buf, base + 2, self.number)
            && write_u8_at(buf, base + 6, u8::from(self.alive))
            && write_u8_at(buf, base + 7, u8::from(self.dead))
            && write_u8_at(buf, base + 8, u8::from(frame_on))
            && write_i32_at(buf, base + 9, 0);
        if ok {
            *cursor = base + ACTOR_SAVEGAME_SIZE;
        }
        ok
    }

    /// `C_actor::SaveGameLoad` (`0x406b00`, packed `S_actor_savegame`).
    pub fn save_game_load<W: ActorWorld>(
        &mut self,
        buf: &[u8],
        cursor: &mut usize,
        world: &mut W,
    ) -> bool {
        let base = *cursor;
        let Some(version) = read_u8_at(buf, base) else {
            return false;
        };
        if version != ACTOR_SAVEGAME_VERSION {
            return false;
        }
        let Some(act_state_byte) = read_u8_at(buf, base + 1) else {
            return false;
        };
        let Some(number) = read_i32_at(buf, base + 2) else {
            return false;
        };
        let Some(alive_byte) = read_u8_at(buf, base + 6) else {
            return false;
        };
        let Some(dead_byte) = read_u8_at(buf, base + 7) else {
            return false;
        };
        let Some(frame_on_byte) = read_u8_at(buf, base + 8) else {
            return false;
        };
        let Some(_num_models) = read_i32_at(buf, base + 9) else {
            return false;
        };
        self.number = number;
        self.dead = dead_byte != 0;
        self.alive = alive_byte != 0;
        if let Some(frm) = self.frame {
            world.frame_set_on(frm, frame_on_byte != 0);
        }
        self.set_act_state(act_state_byte as i32, world);
        *cursor = base + ACTOR_SAVEGAME_SIZE;
        true
    }
}

// ============================================================================
// Part 1: `C_airplane` (`game/vehicles/C_airplane.cpp`, 10 target functions)
// ============================================================================

/// Faithful port of `C_airplane` (`game/vehicles/C_airplane.h` & `.cpp`).
#[derive(Debug, Clone, PartialEq)]
pub struct Airplane {
    pub actor: ActorBase,
    pub acceleration: f32,
    pub max_speed: f32,
    pub start_speed: f32,
    pub propeller_speed: f32,
    pub taxi_speed: f32,
    pub turn_factor: f32,
    pub pitch_min: f32,
    pub pitch_max: f32,
    pub sound_ids: [i32; AIRPLANE_SOUNDS],
    pub propeller_turn_start: f32,
    pub propeller_turn_max: f32,
    pub propeller_turn_accel: f32,
    pub max_energy: f32,
    pub particle_damaged: i32,
    pub particle_destroyed: i32,
    pub state: i32,
    pub speed: f32,
    pub turn_progress: f32,
    pub rot_pitch: Quat,
    pub rot: Quat,
    pub rot_init: Quat,
    pub rot_from: Quat,
    pub rot_to: Quat,
    pub node: Option<usize>,
    pub prev_node: Option<usize>,
    pub vrt: Vec<FrameId>,
    pub on_vrt: Vec<FrameId>,
    pub propeller_angle: f32,
    pub propeller_turn: f32,
    pub propeller_axis: Vec3,
    pub sounds: [Option<SoundId>; AIRPLANE_SOUNDS],
    pub sound_old: i32,
    pub sound_new: i32,
    pub sound_old_volume: f32,
    pub sound_new_volume: f32,
    pub show_on_vrt: bool,
    pub show_vrt: bool,
    pub show_damage: bool,
    pub coll_engine_left: Option<DynamicCollObject>,
    pub coll_engine_right: Option<DynamicCollObject>,
    pub coll_parts: [Option<DynamicCollObject>; AIRPLANE_PARTS],
    pub inv_matrix: Mat4,
    pub start_node_id: i32,
    pub engine_energy_left: f32,
    pub engine_energy_right: f32,
    pub smoke_particle_left: i32,
    pub smoke_particle_right: i32,
    pub smoke_state_left: i32,
    pub smoke_state_right: i32,
    pub part_frames: [Option<FrameId>; AIRPLANE_PARTS],
    pub part_matrix: [Mat4; AIRPLANE_PARTS],
    pub part_inv: [Mat4; AIRPLANE_PARTS],
}

impl Airplane {
    /// Constructor defaults (`C_airplane::C_airplane`, `0x409390`).
    pub fn new(id: ActorId) -> Self {
        let max_energy = 400.0;
        Self {
            actor: ActorBase::new(id, ACTOR_AIRPLANE),
            acceleration: 5.0,
            max_speed: 25.0,
            start_speed: 0.0,
            propeller_speed: 5.0,
            taxi_speed: 9.0,
            turn_factor: 1.0,
            pitch_min: 0.8,
            pitch_max: 1.5,
            sound_ids: [
                AIRPLANE_SNDID_IDLE,
                AIRPLANE_SNDID_TAKEOFF,
                AIRPLANE_SNDID_FLIGHT,
            ],
            propeller_turn_start: 0.01,
            propeller_turn_max: 0.1,
            propeller_turn_accel: 0.015,
            max_energy,
            particle_damaged: AIRPLANE_PARTICLE_DAMAGED,
            particle_destroyed: AIRPLANE_PARTICLE_DESTROYED,
            state: AIRPLANE_STATE_NONE,
            speed: 0.0,
            turn_progress: 0.0,
            rot_pitch: Quat::IDENTITY,
            rot: Quat::IDENTITY,
            rot_init: Quat::IDENTITY,
            rot_from: Quat::IDENTITY,
            rot_to: Quat::IDENTITY,
            node: None,
            prev_node: None,
            vrt: Vec::new(),
            on_vrt: Vec::new(),
            propeller_angle: 0.0,
            propeller_turn: 0.0,
            propeller_axis: Vec3::UNIT_Z,
            sounds: [None; AIRPLANE_SOUNDS],
            sound_old: -1,
            sound_new: -1,
            sound_old_volume: 0.0,
            sound_new_volume: 0.0,
            show_on_vrt: false,
            show_vrt: false,
            show_damage: false,
            coll_engine_left: None,
            coll_engine_right: None,
            coll_parts: [None, None, None, None],
            inv_matrix: Mat4::IDENTITY,
            start_node_id: 666,
            engine_energy_left: max_energy,
            engine_energy_right: max_energy,
            smoke_particle_left: -1,
            smoke_particle_right: -1,
            smoke_state_left: AIRPLANE_SMOKE_NONE,
            smoke_state_right: AIRPLANE_SMOKE_NONE,
            part_frames: [None; AIRPLANE_PARTS],
            part_matrix: [Mat4::IDENTITY; AIRPLANE_PARTS],
            part_inv: [Mat4::IDENTITY; AIRPLANE_PARTS],
        }
    }

    /// `C_airplane::SaveData` (`0x00409580`, RVA `0x9580`, `C_airplane.cpp:77`).
    pub fn save_data(&self, chunk: &mut ChunkWriter) -> bool {
        chunk.write_u8(AIRPLANE_DATA_VERSION);
        chunk.write_f32(self.acceleration);
        chunk.write_f32(self.max_speed);
        chunk.write_f32(self.start_speed);
        chunk.write_f32(self.turn_factor);
        chunk.write_f32(self.pitch_min);
        chunk.write_f32(self.pitch_max);
        for &sid in &self.sound_ids {
            chunk.write_i32(sid);
        }
        chunk.write_f32(self.propeller_turn_start);
        chunk.write_f32(self.propeller_turn_max);
        chunk.write_f32(self.propeller_turn_accel);
        chunk.write_f32(self.max_energy);
        chunk.write_i32(self.particle_damaged);
        chunk.write_i32(self.particle_destroyed);
        chunk.write_f32(self.propeller_speed);
        chunk.write_f32(self.taxi_speed);
        true
    }

    /// `C_airplane::LoadData` (`0x004097c0`, RVA `0x97c0`, `C_airplane.cpp:101`).
    pub fn load_data(&mut self, chunk: &mut ChunkReader<'_>) -> bool {
        let Some(_version) = chunk.read_u8() else {
            return false;
        };
        let Some(acceleration) = chunk.read_f32() else {
            return false;
        };
        let Some(max_speed) = chunk.read_f32() else {
            return false;
        };
        let Some(start_speed) = chunk.read_f32() else {
            return false;
        };
        let Some(turn_factor) = chunk.read_f32() else {
            return false;
        };
        let Some(pitch_min) = chunk.read_f32() else {
            return false;
        };
        let Some(pitch_max) = chunk.read_f32() else {
            return false;
        };
        let mut sound_ids = [0i32; AIRPLANE_SOUNDS];
        for slot in &mut sound_ids {
            let Some(sid) = chunk.read_i32() else {
                return false;
            };
            *slot = sid;
        }
        let Some(propeller_turn_start) = chunk.read_f32() else {
            return false;
        };
        let Some(propeller_turn_max) = chunk.read_f32() else {
            return false;
        };
        let Some(propeller_turn_accel) = chunk.read_f32() else {
            return false;
        };
        let Some(max_energy) = chunk.read_f32() else {
            return false;
        };
        let Some(particle_damaged) = chunk.read_i32() else {
            return false;
        };
        let Some(particle_destroyed) = chunk.read_i32() else {
            return false;
        };
        let Some(propeller_speed) = chunk.read_f32() else {
            return false;
        };
        let Some(taxi_speed) = chunk.read_f32() else {
            return false;
        };

        self.acceleration = acceleration;
        self.max_speed = max_speed;
        self.start_speed = start_speed;
        self.turn_factor = turn_factor;
        self.pitch_min = pitch_min;
        self.pitch_max = pitch_max;
        self.sound_ids = sound_ids;
        self.propeller_turn_start = propeller_turn_start;
        self.propeller_turn_max = propeller_turn_max;
        self.propeller_turn_accel = propeller_turn_accel;
        self.max_energy = max_energy;
        self.particle_damaged = particle_damaged;
        self.particle_destroyed = particle_destroyed;
        self.propeller_speed = propeller_speed;
        self.taxi_speed = taxi_speed;
        true
    }

    /// `C_airplane::DuplicateFrom` (`0x00409a40`, RVA `0x9a40`, `C_airplane.cpp:124`).
    ///
    /// Matches VC6 exactly: copies all scene parameters except `propeller_speed`.
    pub fn duplicate_from(&mut self, src: &Self) {
        self.acceleration = src.acceleration;
        self.max_speed = src.max_speed;
        self.start_speed = src.start_speed;
        self.turn_factor = src.turn_factor;
        self.pitch_min = src.pitch_min;
        self.pitch_max = src.pitch_max;
        self.sound_ids = src.sound_ids;
        self.propeller_turn_start = src.propeller_turn_start;
        self.propeller_turn_max = src.propeller_turn_max;
        self.propeller_turn_accel = src.propeller_turn_accel;
        self.max_energy = src.max_energy;
        self.particle_damaged = src.particle_damaged;
        self.particle_destroyed = src.particle_destroyed;
        self.taxi_speed = src.taxi_speed;
    }

    /// `C_airplane::GetEnginesPos` (`0x40cd40`).
    pub fn get_engines_pos<W: AirplaneWorld>(&self, world: &W) -> (Vec3, Vec3, Vec3) {
        let rot = self
            .actor
            .frame
            .map(|f| world.frame_rot(f))
            .unwrap_or(self.rot);
        let m = rot.rotation_matrix();
        let side = Vec3::UNIT_X.mul_mat4(&m).normalized();
        let up = Vec3::UNIT_Y.mul_mat4(&m).normalized();
        let dir = Vec3::UNIT_Z.mul_mat4(&m).normalized();
        let engine_left = (self.actor.pos - side * 2.9) + dir * 4.0;
        let engine_right = (self.actor.pos + side * 2.9) + dir * 4.0;
        let nose = (self.actor.pos + up * 0.7) + dir * 7.5;
        (engine_left, engine_right, nose)
    }

    /// `C_airplane::GetEnginesPosLocal` (`0x40d3a0`).
    pub const fn get_engines_pos_local() -> (Vec3, Vec3, Vec3) {
        (
            Vec3::new(-2.9, 0.0, 4.0),
            Vec3::new(2.9, 0.0, 4.0),
            Vec3::new(0.0, 0.0, 4.0),
        )
    }

    /// `C_airplane::InitVrtule` (`0x40c810`).
    pub fn init_vrtule<W: AirplaneWorld>(&self, world: &mut W) {
        for &frm in self.vrt.iter().rev() {
            world.frame_set_on(frm, self.show_vrt);
        }
        for &frm in self.on_vrt.iter().rev() {
            world.frame_set_on(frm, self.show_on_vrt);
        }
    }

    /// `C_airplane::InitSounds` (`0x40d5c0`).
    pub fn init_sounds<W: AirplaneWorld>(&mut self, world: &mut W) {
        self.sound_old = -1;
        self.sound_new = -1;
        self.sound_old_volume = 0.0;
        self.sound_new_volume = 0.0;
        for i in 0..AIRPLANE_SOUNDS {
            self.sounds[i] = None;
            if let Some(snd) = world.create_sound() {
                if !world.sound_construct(snd, self.sound_ids[i]) {
                    world.sound_release(snd);
                } else {
                    world.sound_set_on(snd, false, false);
                    world.sound_set_loop(snd, true);
                    if let Some(frm) = self.actor.frame {
                        world.sound_link_to(snd, frm);
                    }
                    world.sound_add_to_primary_sector(snd);
                    self.sounds[i] = Some(snd);
                }
            }
        }
    }

    /// `C_airplane::ReleaseSounds` (`0x40d680`).
    pub fn release_sounds<W: AirplaneWorld>(&mut self, world: &mut W) {
        for slot in &mut self.sounds {
            if let Some(snd) = slot.take() {
                world.sound_delete_from_primary_sector(snd);
                world.sound_release(snd);
            }
        }
    }

    /// `C_airplane::PlaySound` (`0x40d980`).
    pub fn play_sound<W: AirplaneWorld>(&mut self, sound: i32, world: &mut W) {
        if (0..AIRPLANE_SOUNDS as i32).contains(&sound) && sound != self.sound_new {
            self.sound_old = self.sound_new;
            self.sound_old_volume = self.sound_new_volume;
            self.sound_new = sound;
            self.sound_new_volume = 0.0;
            if let Some(snd) = self.sounds[sound as usize] {
                world.sound_set_volume(snd, 0.0);
                world.sound_set_on(snd, true, true);
            }
        }
    }

    /// `C_airplane::TickSounds` (`0x40d9f0`).
    pub fn tick_sounds<W: AirplaneWorld>(&mut self, time: u32, world: &mut W) {
        if self.sound_old != -1 {
            self.sound_old_volume -= time as f32 / 6000.0;
            if self.sound_old_volume <= 0.0 {
                if let Some(Some(snd)) = self.sounds.get(self.sound_old as usize) {
                    world.sound_set_on(*snd, false, false);
                }
                self.sound_old = -1;
                self.sound_old_volume = 0.0;
            } else if let Some(Some(snd)) = self.sounds.get(self.sound_old as usize) {
                world.sound_set_volume(*snd, self.sound_old_volume);
            }
        }
        if self.sound_new != -1 && self.sound_new_volume.to_bits() != 1.0_f32.to_bits() {
            self.sound_new_volume += time as f32 / 6000.0;
            if self.sound_new_volume > 1.0 {
                self.sound_new_volume = 1.0;
            }
            if let Some(Some(snd)) = self.sounds.get(self.sound_new as usize) {
                world.sound_set_volume(*snd, self.sound_new_volume);
            }
        }
        let dir = self
            .actor
            .frame
            .map(|f| world.frame_dir(f))
            .unwrap_or(self.actor.dir);
        let velocity = dir * self.speed;
        if let Some(snd) = usize::try_from(self.sound_old)
            .ok()
            .and_then(|idx| self.sounds.get(idx).copied().flatten())
        {
            world.sound_set_velocity(snd, velocity);
        }
        if let Some(snd) = usize::try_from(self.sound_new)
            .ok()
            .and_then(|idx| self.sounds.get(idx).copied().flatten())
        {
            world.sound_set_velocity(snd, velocity);
        }
    }

    /// `C_airplane::ShowDamageIndicator` (`0x40ddd0`).
    pub fn show_damage_indicator<W: AirplaneWorld>(&mut self, show: bool, world: &mut W) {
        self.show_damage = show;
        if show {
            let denom = 2.0 * self.max_energy;
            let ratio = if denom.abs() >= MRG_ZERO {
                (self.engine_energy_left + self.engine_energy_right) / denom
            } else {
                0.0
            };
            world.set_refulling_indicator(ratio);
            world.set_indicator_flag(INDF_REFULLING);
        } else {
            world.clear_indicator_flag(INDF_REFULLING);
        }
    }

    /// `C_airplane::UpdateParticles` (`0x40cb00`).
    pub fn update_particles<W: AirplaneWorld>(&mut self, world: &mut W) {
        let (pos1, pos2, _pos3) = Self::get_engines_pos_local();
        if self.engine_energy_left == 0.0 {
            if self.smoke_state_left != AIRPLANE_SMOKE_DESTROYED {
                if self.smoke_particle_left != -1 {
                    world.destroy_particle(self.smoke_particle_left);
                }
                let spawn = ParticleSpawn {
                    particle_id: self.particle_destroyed,
                    pos: pos1,
                    dir: Vec3::UNIT_Z,
                    flags: 0,
                    frame: self.actor.frame,
                };
                self.smoke_particle_left = world.create_particle(&spawn);
                self.smoke_state_left = AIRPLANE_SMOKE_DESTROYED;
            }
        } else if self.max_energy * 0.5 > self.engine_energy_left
            && self.smoke_state_left != AIRPLANE_SMOKE_DAMAGED
        {
            if self.smoke_particle_left != -1 {
                world.destroy_particle(self.smoke_particle_left);
            }
            let spawn = ParticleSpawn {
                particle_id: self.particle_damaged,
                pos: pos1,
                dir: Vec3::UNIT_Z,
                flags: 0,
                frame: self.actor.frame,
            };
            self.smoke_particle_left = world.create_particle(&spawn);
            self.smoke_state_left = AIRPLANE_SMOKE_DAMAGED;
        }

        if self.engine_energy_right == 0.0 {
            if self.smoke_state_right != AIRPLANE_SMOKE_DESTROYED {
                if self.smoke_particle_right != -1 {
                    world.destroy_particle(self.smoke_particle_right);
                }
                let spawn = ParticleSpawn {
                    particle_id: self.particle_destroyed,
                    pos: pos2,
                    dir: Vec3::UNIT_Z,
                    flags: 0,
                    frame: self.actor.frame,
                };
                self.smoke_particle_right = world.create_particle(&spawn);
                self.smoke_state_right = AIRPLANE_SMOKE_DESTROYED;
            }
        } else if self.max_energy * 0.5 > self.engine_energy_right
            && self.smoke_state_right != AIRPLANE_SMOKE_DAMAGED
        {
            if self.smoke_particle_right != -1 {
                world.destroy_particle(self.smoke_particle_right);
            }
            let spawn = ParticleSpawn {
                particle_id: self.particle_damaged,
                pos: pos2,
                dir: Vec3::UNIT_Z,
                flags: 0,
                frame: self.actor.frame,
            };
            self.smoke_particle_right = world.create_particle(&spawn);
            self.smoke_state_right = AIRPLANE_SMOKE_DAMAGED;
        }
    }

    /// `C_airplane::Vrtule` (`0x40ba70`).
    pub fn vrtule<W: AirplaneWorld>(&mut self, time: u32, world: &mut W) {
        if self.speed > self.propeller_speed && self.show_vrt {
            self.show_vrt = false;
            self.show_on_vrt = true;
            self.propeller_angle = 0.0;
            self.init_vrtule(world);
        }
        if self.show_vrt {
            for &frm in &self.vrt {
                self.propeller_angle += self.propeller_turn;
                if self.propeller_angle > TAU {
                    self.propeller_angle -= TAU;
                }
                world.frame_set_dir(frm, self.propeller_axis, self.propeller_angle);
                world.frame_update(frm);
            }
            if self.propeller_turn < self.propeller_turn_max {
                self.propeller_turn += time as f32 * self.propeller_turn_accel * 0.001;
            }
            // Preserves VC6 C_airplane.cpp:451-452 (`<` rather than `>`).
            if self.propeller_turn < self.propeller_turn_max {
                self.propeller_turn = self.propeller_turn_max;
            }
        }
        if self.show_on_vrt {
            for &frm in &self.on_vrt {
                self.propeller_angle += 0.02;
                if self.propeller_angle > TAU {
                    self.propeller_angle -= TAU;
                }
                world.frame_set_dir(frm, self.propeller_axis, self.propeller_angle);
                world.frame_update(frm);
            }
        }
    }

    /// `C_airplane::NextNode` (`0x40a8e0`).
    pub fn next_node<W: AirplaneWorld>(&mut self, world: &mut W) {
        self.turn_progress = 0.0;
        let Some(cur_node) = self.node else {
            return;
        };
        let mut next: Option<usize> = None;
        for conn in world.web_node_conns(cur_node).into_iter().rev() {
            if (conn.flags & WEBF_ONEWAY) == 0 {
                next = Some(conn.node);
            }
        }
        let Some(next_idx) = next else {
            self.state = AIRPLANE_STATE_NONE;
            self.actor.set_act_state(ACTSTATE_NONE, world);
            if let Some(frm) = self.actor.frame {
                world.frame_set_on(frm, false);
            }
            return;
        };
        self.prev_node = Some(cur_node);
        self.node = Some(next_idx);

        let mut after: Option<usize> = None;
        for conn in world.web_node_conns(next_idx).into_iter().rev() {
            if (conn.flags & WEBF_ONEWAY) == 0 {
                after = Some(conn.node);
            }
        }
        if let (Some(after_idx), Some(frm)) = (after, self.actor.frame) {
            if let (Some(mut node_pos), Some(mut after_pos), Some(mut prev_pos)) = (
                world.web_node_pos(next_idx),
                world.web_node_pos(after_idx),
                world.web_node_pos(cur_node),
            ) {
                node_pos.y = 0.0;
                prev_pos.y = 0.0;
                after_pos.y = 0.0;
                let from_prev = node_pos - prev_pos;
                let to_after = after_pos - node_pos;
                let angle = from_prev.angle_to(to_after);
                let orig_dir = world.frame_dir(frm);
                world.frame_set_dir(frm, to_after, 0.0);
                self.rot_to = world.frame_rot(frm);
                let local_mat = world.frame_local_matrix(frm);
                let turn = Quat::make_axis_angle(local_mat.row(2), angle * self.turn_factor);
                if self.state == AIRPLANE_STATE_FLYING {
                    self.rot_pitch = Quat::make_axis_angle(local_mat.row(0), -0.24);
                }
                world.frame_set_dir(frm, orig_dir, 0.0);
                if self.state != AIRPLANE_STATE_STANDING {
                    self.rot_to = (self.rot_to * self.rot_pitch) * turn;
                }
            }
        }
        self.rot_from = self.rot;
    }

    /// `C_airplane::AI_fly` (`0x40ae30`).
    pub fn ai_fly<W: AirplaneWorld>(&mut self, time: u32, world: &mut W) {
        let Some(cur_node) = self.node else {
            return;
        };
        let Some(target) = world.web_node_pos(cur_node) else {
            return;
        };
        if let Some(prev_idx) = self.prev_node {
            if let Some(prev_pos) = world.web_node_pos(prev_idx) {
                let seg_vec = target - prev_pos;
                let mut pos2 = prev_pos + seg_vec * self.turn_progress;
                let seg_dir = seg_vec.normalized();
                let advance = seg_dir * self.speed * (time as f32) * 0.001;
                pos2 += advance;
                let total_len = seg_vec.magnitude_xzy();
                if total_len > MRG_ZERO {
                    self.turn_progress = (pos2 - prev_pos).magnitude_xzy() / total_len;
                }
                let mut next: Option<usize> = None;
                for conn in world.web_node_conns(cur_node).into_iter().rev() {
                    if (conn.flags & WEBF_ONEWAY) != 0 {
                        continue;
                    }
                    next = Some(conn.node);
                }
                if let Some(next_idx) = next {
                    if let Some(next_pos) = world.web_node_pos(next_idx) {
                        self.actor.dir =
                            target + (next_pos - target) * self.turn_progress - self.actor.pos;
                    } else {
                        self.actor.dir = target - self.actor.pos;
                    }
                } else {
                    self.actor.dir = target - self.actor.pos;
                }
            } else {
                self.actor.dir = target - self.actor.pos;
            }
        } else {
            self.actor.dir = target - self.actor.pos;
        }
        self.actor.dir.normalize();

        let disp = self.actor.dir * self.speed * (time as f32) * 0.001;
        let rot = self
            .actor
            .frame
            .map(|f| world.frame_rot(f))
            .unwrap_or(self.rot);
        let from = self.actor.pos + Vec3::new(0.0, 0.3, 4.4).mul_mat4(&rot.rotation_matrix());

        let mut excluded = Vec::with_capacity(6);
        if let Some(ref c) = self.coll_engine_left {
            excluded.push(c.id);
        }
        if let Some(ref c) = self.coll_engine_right {
            excluded.push(c.id);
        }
        for part in self.coll_parts.iter().flatten() {
            excluded.push(part.id);
        }
        let query = SphereSweepQuery {
            from,
            disp,
            radius: 2.7,
            excluded_colls: excluded,
            flags: 0,
            flags2: COLF_ALL,
        };
        if let Some(hit) = world.test_sphere_b(&query) {
            if (hit.flags & DYNCOLL_DYNAMIC) != 0 {
                if let Some(owner) = hit.owner {
                    if matches!(hit.owner_type, ACTOR_HUMAN | ACTOR_ENTITY | ACTOR_PLAYER) {
                        let actor_pos = hit
                            .owner_frame
                            .map(|f| world.frame_world_pos(f))
                            .unwrap_or(hit.hit_pos);
                        let p = Vec2::new(actor_pos.x, actor_pos.z);
                        let dir2 = Vec2::new(disp.x, disp.z);
                        let line = Vec2::new(from.x, from.z);
                        let dist = p.distance_to_line(line, dir2);
                        let mut side = if dist < 0.0 {
                            Vec3::new(disp.z, disp.y, -disp.x)
                        } else {
                            Vec3::new(-disp.z, disp.y, disp.x)
                        };
                        side.normalize();
                        side *= 5.0;
                        let ev = CollisionEvent {
                            other: Some(self.actor.id),
                            point: from,
                            vel: side,
                            normal: hit.hit_normal,
                            force: 4000.0,
                            frame: self.actor.frame,
                        };
                        world.notify_actor_collision(owner, &ev);
                    }
                }
            }
        }
        self.actor.pos += disp;
    }

    /// `C_airplane::GameInit` (`0x00409b00`, RVA `0x9b00`, `C_airplane.cpp:144`).
    pub fn game_init<W: AirplaneWorld>(&mut self, world: &mut W) {
        self.actor.game_init(world);
        let Some(frm) = self.actor.frame else {
            return;
        };
        let frame_rot = world.frame_rot(frm);
        self.rot_init = frame_rot;
        self.rot = frame_rot;
        self.rot_from = frame_rot;
        self.rot_pitch = Quat::make_axis_angle(world.frame_dir(frm), -0.24);
        self.rot_to = self.rot_from;
        self.show_vrt = true;
        self.prev_node = None;
        self.propeller_angle = 0.0;
        self.show_on_vrt = false;
        self.propeller_turn = self.propeller_turn_start;
        self.speed = self.start_speed;
        self.inv_matrix = world.frame_matrix(frm);
        self.inv_matrix.invert();

        let (left_pos, right_pos, _unused) = self.get_engines_pos(world);
        let mut coll_left = DynamicCollObject {
            id: 0,
            coll_type: DYNCOLL_SPHERE,
            frame: Some(frm),
            flags: DYNCOLLF_UPPER,
            bsphere: BSphere {
                pos: left_pos,
                radius: 0.9,
            },
            bbox: BBox::default(),
            matrix: None,
            inv_matrix: None,
            owner: self.actor.id,
        };
        coll_left.id = world.dyn_insert(coll_left.clone());
        self.coll_engine_left = Some(coll_left);

        let mut coll_right = DynamicCollObject {
            id: 0,
            coll_type: DYNCOLL_SPHERE,
            frame: Some(frm),
            flags: DYNCOLLF_UPPER,
            bsphere: BSphere {
                pos: right_pos,
                radius: 0.9,
            },
            bbox: BBox::default(),
            matrix: None,
            inv_matrix: None,
            owner: self.actor.id,
        };
        coll_right.id = world.dyn_insert(coll_right.clone());
        self.coll_engine_right = Some(coll_right);

        for i in 0..AIRPLANE_PARTS {
            let dummy_name = format!("Dummy0{}", i + 1);
            let child = world.frame_find_child(frm, &dummy_name);
            self.part_frames[i] = child;
            if let Some(pf) = child {
                if world.frame_type(pf) == FRAME_DUMMY {
                    let scale = world.frame_world_scale(pf);
                    let mut pm = world.frame_matrix(pf);
                    let mut r0 = pm.row(0);
                    let mut r1 = pm.row(1);
                    let mut r2 = pm.row(2);
                    r0 /= scale.x;
                    r1 /= scale.y;
                    r2 /= scale.z;
                    pm.set_row(0, r0);
                    pm.set_row(1, r1);
                    pm.set_row(2, r2);
                    let mut pinv = pm;
                    pinv.invert();
                    self.part_matrix[i] = pm;
                    self.part_inv[i] = pinv;

                    let mut bbox = world.frame_bbox(pf);
                    let radius = (bbox.max - bbox.min).mul_component(scale).magnitude() * 0.5;
                    bbox.min = bbox.min.mul_component(scale);
                    bbox.max = bbox.max.mul_component(scale);
                    let mut coll_part = DynamicCollObject {
                        id: 0,
                        coll_type: DYNCOLL_OBB,
                        frame: Some(frm),
                        flags: DYNCOLLF_LOWER,
                        bsphere: BSphere {
                            pos: world.frame_world_pos(pf),
                            radius,
                        },
                        bbox,
                        matrix: Some(pm),
                        inv_matrix: Some(pinv),
                        owner: self.actor.id,
                    };
                    coll_part.id = world.dyn_insert(coll_part.clone());
                    self.coll_parts[i] = Some(coll_part);
                    continue;
                }
            }
            self.coll_parts[i] = None;
        }

        self.engine_energy_left = self.max_energy;
        self.engine_energy_right = self.max_energy;
        self.smoke_particle_right = -1;
        self.smoke_particle_left = -1;
        self.smoke_state_right = AIRPLANE_SMOKE_NONE;
        self.smoke_state_left = AIRPLANE_SMOKE_NONE;
        self.vrt.clear();
        self.on_vrt.clear();

        for i in 0..3 {
            let vrt_name = format!("vrt{}", i + 1);
            if let Some(child) = world.frame_find_child(frm, &vrt_name) {
                self.vrt.push(child);
                self.propeller_axis = world.frame_dir(child);
            }
            let on_vrt_name = format!("on_vrt{}", i + 1);
            if let Some(child) = world.frame_find_child(frm, &on_vrt_name) {
                self.on_vrt.push(child);
                self.propeller_axis = world.frame_dir(child);
            }
        }

        self.init_vrtule(world);
        self.init_sounds(world);
        self.state = AIRPLANE_STATE_NONE;
        world.debustize_frame(frm);
        self.play_sound(AIRPLANE_SOUND_IDLE, world);
        self.show_damage_indicator(false, world);
    }

    /// `C_airplane::GameDone` (`0x0040a800`, RVA `0xa800`, `C_airplane.cpp:250`).
    pub fn game_done<W: AirplaneWorld>(&mut self, world: &mut W) {
        self.actor.game_done(world);
        self.show_damage_indicator(false, world);
        if let Some(c) = self.coll_engine_left.take() {
            world.dyn_erase(c.id);
        }
        if let Some(c) = self.coll_engine_right.take() {
            world.dyn_erase(c.id);
        }
        for slot in &mut self.coll_parts {
            if let Some(c) = slot.take() {
                world.dyn_erase(c.id);
            }
        }
        self.release_sounds(world);
        if self.smoke_particle_left != -1 {
            world.destroy_particle(self.smoke_particle_left);
        }
        if self.smoke_particle_right != -1 {
            world.destroy_particle(self.smoke_particle_right);
        }
        self.actor.act_flags = 0;
    }

    /// `C_airplane::AI` (`0x0040bc10`, RVA `0xbc10`, `C_airplane.cpp:467`).
    pub fn ai<W: AirplaneWorld>(&mut self, time: u32, world: &mut W) {
        if self.state != AIRPLANE_STATE_NONE {
            if let Some(node_pos) = self.node.and_then(|idx| world.web_node_pos(idx)) {
                if self.turn_progress >= 1.0 || (self.actor.pos - node_pos).magnitude2() < 0.5 {
                    self.next_node(world);
                    let prev_is_stop = self
                        .prev_node
                        .and_then(|idx| world.web_node_id(idx))
                        .is_some_and(|id| id == self.start_node_id + 1);
                    if prev_is_stop && self.state == AIRPLANE_STATE_STANDING {
                        self.state = AIRPLANE_STATE_NONE;
                        self.speed = 0.0;
                    }
                }
            }
            self.ai_fly(time, world);
            self.rot = self.rot_from.slerp(self.rot_to, self.turn_progress);
            match self.state {
                AIRPLANE_STATE_FLYING => {
                    if self.speed < self.max_speed {
                        self.speed += (time as f32) * self.acceleration * 0.001;
                    }
                    if let Some(snd) = self.sounds[1] {
                        if world.sound_is_on(snd) && self.max_speed.abs() >= MRG_ZERO {
                            let freq = self.pitch_min
                                + (self.speed / self.max_speed) * (self.pitch_max - self.pitch_min);
                            world.sound_set_frequency(snd, freq);
                        }
                    }
                    if self.speed >= self.max_speed {
                        self.play_sound(AIRPLANE_SOUND_FLIGHT, world);
                    }
                }
                AIRPLANE_STATE_STANDING => {
                    let is_stop_node = self
                        .node
                        .and_then(|idx| world.web_node_id(idx))
                        .is_some_and(|id| id == self.start_node_id + 1);
                    if is_stop_node {
                        if let (Some(n_pos), Some(p_pos)) = (
                            self.node.and_then(|idx| world.web_node_pos(idx)),
                            self.prev_node.and_then(|idx| world.web_node_pos(idx)),
                        ) {
                            let seg = (n_pos - p_pos).magnitude2();
                            if seg > MRG_ZERO {
                                self.speed = (n_pos - self.actor.pos).magnitude2() / seg
                                    * self.taxi_speed;
                            }
                        }
                    } else if self.speed < self.taxi_speed {
                        self.speed += (time as f32) * self.acceleration * 0.001;
                    }
                    self.play_sound(AIRPLANE_SOUND_IDLE, world);
                }
                _ => {}
            }
        }
        self.vrtule(time, world);
        self.tick_sounds(time, world);
        let show = self.show_damage;
        self.show_damage_indicator(show, world);
    }

    /// `C_airplane::Update` (`0x0040bec0`, RVA `0xbec0`, `C_airplane.cpp:512`).
    pub fn update<W: AirplaneWorld>(&mut self, _time: u32, world: &mut W) {
        if (self.actor.act_flags & (ACTF_CUTSCENE_PLAYED | ACTF_CUTSCENE_PLAY)) != 0 {
            return;
        }
        if let Some(frm) = self.actor.frame {
            world.frame_set_pos(frm, self.actor.pos);
            world.frame_set_rot(frm, self.rot);
            world.frame_update(frm);
        }
        if self.state != AIRPLANE_STATE_NONE {
            if let Some(frm) = self.actor.frame {
                self.inv_matrix = world.frame_matrix(frm);
                self.inv_matrix.invert();
            }
            if self.coll_engine_left.is_some() && self.coll_engine_right.is_some() {
                let (l_pos, r_pos, _nose) = self.get_engines_pos(world);
                if let Some(ref mut c) = self.coll_engine_left {
                    c.bsphere.pos = l_pos;
                }
                if let Some(ref mut c) = self.coll_engine_right {
                    c.bsphere.pos = r_pos;
                }
            }
            if let Some(ref c) = self.coll_engine_left {
                world.dyn_update(c);
            }
            if let Some(ref c) = self.coll_engine_right {
                world.dyn_update(c);
            }
            for i in 0..AIRPLANE_PARTS {
                if let (Some(ref mut coll), Some(pf)) =
                    (&mut self.coll_parts[i], self.part_frames[i])
                {
                    coll.bsphere.pos = world.frame_world_pos(pf);
                    let scale = world.frame_world_scale(pf);
                    let mut pm = world.frame_matrix(pf);
                    let mut r0 = pm.row(0);
                    let mut r1 = pm.row(1);
                    let mut r2 = pm.row(2);
                    r0 /= scale.x;
                    r1 /= scale.y;
                    r2 /= scale.z;
                    pm.set_row(0, r0);
                    pm.set_row(1, r1);
                    pm.set_row(2, r2);
                    let mut pinv = pm;
                    pinv.invert();
                    self.part_matrix[i] = pm;
                    self.part_inv[i] = pinv;
                    coll.matrix = Some(pm);
                    coll.inv_matrix = Some(pinv);
                    world.dyn_update(coll);
                }
            }
        }
        let active = world.active_actors();
        for a in active {
            if matches!(a.actor_type, ACTOR_HUMAN | ACTOR_ENTITY | ACTOR_PLAYER) {
                let (l_engine, r_engine, nose) = self.get_engines_pos(world);
                let chest = Vec3::new(a.pos.x, a.pos.y + 1.5, a.pos.z);
                let d_left = (l_engine - chest).magnitude();
                let d_right = (r_engine - chest).magnitude();
                let d_front = (nose - chest).magnitude();
                if d_left < 1.6 || d_right < 1.6 || d_front < 1.6 {
                    let ev = HitEvent {
                        hit_type: HIT_AIRPLANE,
                        dir: self.actor.pos,
                        pos: a.pos - self.actor.pos,
                        normal: self.actor.pos,
                        force: 100.0,
                        attacker: Some(self.actor.id),
                        part: 0,
                        frame: self.actor.frame,
                    };
                    world.notify_actor_hit(a.id, &ev);
                }
            }
        }
    }

    /// `C_airplane::Hit` (`0x0040c880`, RVA `0xc880`, `C_airplane.cpp:629`).
    pub fn hit<W: AirplaneWorld>(&mut self, event: &HitEvent, world: &mut W) -> bool {
        self.actor.set_act_state(ACTSTATE_ACTIVE, world);
        let (pos1, pos2, _pos3) = self.get_engines_pos(world);
        let dist1 = (event.pos - pos1).magnitude();
        let dist2 = (event.pos - pos2).magnitude();
        if dist1 < dist2 {
            self.engine_energy_left -= event.force;
            if self.engine_energy_left < 0.0 {
                self.engine_energy_left = 0.0;
            }
            if world.game_effects_option() > OPTION_LOW {
                let fi = FlashInit {
                    pos: pos1,
                    dir: event.dir,
                    count: world.rnd(20) + 20,
                    dir_spread: 2.0,
                    speed_max: 18.0,
                    speed_min: 8.0,
                    time_max: 0.5,
                    time_min: 0.25,
                };
                world.generate_flash(&fi);
            }
        } else {
            self.engine_energy_right -= event.force;
            if self.engine_energy_right < 0.0 {
                self.engine_energy_right = 0.0;
            }
            if world.game_effects_option() > OPTION_LOW {
                let fi = FlashInit {
                    pos: pos2,
                    dir: event.dir,
                    count: world.rnd(20) + 20,
                    dir_spread: 2.0,
                    speed_max: 18.0,
                    speed_min: 8.0,
                    time_max: 0.5,
                    time_min: 0.25,
                };
                world.generate_flash(&fi);
            }
        }
        self.update_particles(world);
        true
    }

    /// `C_airplane::SaveGameGetSize` (`0x40d6f0`).
    pub const fn save_game_get_size(&self) -> usize {
        self.actor.save_game_get_size() + AIRPLANE_SAVEGAME_SIZE
    }

    /// `C_airplane::SaveGameSave` (`0x0040d700`, RVA `0xd700`, `C_airplane.cpp:829`).
    ///
    /// Preserves the exact `S_airplane_savegame` (124 bytes, 4-byte aligned) layout and
    /// VC6 cursor behavior (`C_actor::SaveGameSave` advances `*cursor` by 13, while
    /// `C_airplane::SaveGameSave` writes the 124-byte struct without stepping `*cursor`).
    pub fn save_game_save<W: AirplaneWorld>(
        &self,
        buf: &mut [u8],
        cursor: &mut usize,
        world: &W,
    ) -> bool {
        if !self.actor.save_game_save(buf, cursor, world) {
            return false;
        }
        let base = *cursor;
        if buf.len() < base + AIRPLANE_SAVEGAME_SIZE {
            return false;
        }
        let Some(slice) = buf.get_mut(base..base + AIRPLANE_SAVEGAME_SIZE) else {
            return false;
        };
        slice.fill(0);

        let node_idx = self.node.map(|i| i as i32).unwrap_or(-1);
        let prev_node_idx = self.prev_node.map(|i| i as i32).unwrap_or(-1);

        write_u8_at(buf, base, AIRPLANE_SAVEGAME_VERSION)
            && write_i32_at(buf, base + 0x04, self.state)
            && write_vec3_at(buf, base + 0x08, self.actor.pos)
            && write_f32_at(buf, base + 0x14, self.speed)
            && write_f32_at(buf, base + 0x18, self.turn_progress)
            && write_quat_at(buf, base + 0x1c, self.rot)
            && write_quat_at(buf, base + 0x2c, self.rot_init)
            && write_i32_at(buf, base + 0x5c, node_idx)
            && write_i32_at(buf, base + 0x60, prev_node_idx)
            && write_f32_at(buf, base + 0x64, self.propeller_angle)
            && write_f32_at(buf, base + 0x68, self.propeller_turn)
            && write_u8_at(buf, base + 0x6c, u8::from(self.show_on_vrt))
            && write_u8_at(buf, base + 0x6d, u8::from(self.show_vrt))
            && write_f32_at(buf, base + 0x70, self.engine_energy_left)
            && write_f32_at(buf, base + 0x74, self.engine_energy_right)
            && write_i32_at(buf, base + 0x78, self.sound_new)
    }

    /// `C_airplane::SaveGameLoad` (`0x0040d830`, RVA `0xd830`, `C_airplane.cpp:855`).
    pub fn save_game_load<W: AirplaneWorld>(
        &mut self,
        buf: &[u8],
        cursor: &mut usize,
        world: &mut W,
    ) -> bool {
        if !self.actor.save_game_load(buf, cursor, world) {
            return false;
        }
        let base = *cursor;
        let Some(version) = read_u8_at(buf, base) else {
            return false;
        };
        if version != AIRPLANE_SAVEGAME_VERSION {
            return false;
        }
        let Some(state) = read_i32_at(buf, base + 0x04) else {
            return false;
        };
        let Some(pos) = read_vec3_at(buf, base + 0x08) else {
            return false;
        };
        let Some(speed) = read_f32_at(buf, base + 0x14) else {
            return false;
        };
        let Some(turn_progress) = read_f32_at(buf, base + 0x18) else {
            return false;
        };
        let Some(rot) = read_quat_at(buf, base + 0x1c) else {
            return false;
        };
        let Some(rot_init) = read_quat_at(buf, base + 0x2c) else {
            return false;
        };
        let Some(node_idx) = read_i32_at(buf, base + 0x5c) else {
            return false;
        };
        let Some(prev_node_idx) = read_i32_at(buf, base + 0x60) else {
            return false;
        };
        let Some(propeller_angle) = read_f32_at(buf, base + 0x64) else {
            return false;
        };
        let Some(propeller_turn) = read_f32_at(buf, base + 0x68) else {
            return false;
        };
        let Some(show_on_vrt) = read_u8_at(buf, base + 0x6c) else {
            return false;
        };
        let Some(show_vrt) = read_u8_at(buf, base + 0x6d) else {
            return false;
        };
        let Some(engine_energy_left) = read_f32_at(buf, base + 0x70) else {
            return false;
        };
        let Some(engine_energy_right) = read_f32_at(buf, base + 0x74) else {
            return false;
        };
        let Some(sound_new) = read_i32_at(buf, base + 0x78) else {
            return false;
        };

        self.state = state;
        self.actor.pos = pos;
        self.speed = speed;
        self.turn_progress = turn_progress;
        self.rot = rot;
        self.rot_init = rot_init;
        let num_nodes = world.web_num_nodes();
        self.node = if node_idx >= 0 && (node_idx as usize) < num_nodes {
            Some(node_idx as usize)
        } else {
            None
        };
        self.prev_node = if prev_node_idx >= 0 && (prev_node_idx as usize) < num_nodes {
            Some(prev_node_idx as usize)
        } else {
            None
        };
        self.propeller_angle = propeller_angle;
        self.propeller_turn = propeller_turn;
        self.show_on_vrt = show_on_vrt != 0;
        self.show_vrt = show_vrt != 0;
        self.engine_energy_left = engine_energy_left;
        self.engine_energy_right = engine_energy_right;
        self.play_sound(sound_new, world);
        self.init_vrtule(world);
        self.update(0, world);
        self.update_particles(world);
        true
    }
}

// ============================================================================
// Part 2: `C_PhThing` (`game/actors/C_PhThings.cpp`, 3 target functions + base)
// ============================================================================

/// Surrounding actor contact entry (`C_PhThing::S_SURR_ACT`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SurrAct {
    pub pos: Vec3,
    pub actor_id: ActorId,
    pub time: i32,
}

/// Faithful port of `C_PhThing` (`game/actors/C_PhThings.h` & `.cpp`).
#[derive(Debug, Clone, PartialEq)]
pub struct PhThing {
    pub actor: ActorBase,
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

impl PhThing {
    /// Constructor defaults (`C_PhThing::C_PhThing`, `0x459e90`).
    pub fn new(id: ActorId, actor_type: i32) -> Self {
        Self {
            actor: ActorBase::new(id, actor_type),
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
            coll: DynamicCollObject::default(),
            contact_normal: Vec3::UNIT_Y,
            matrix: Mat4::IDENTITY,
            inv_matrix: Mat4::IDENTITY,
            rot_matrix: Mat4::IDENTITY,
            inv_rot_matrix: Mat4::IDENTITY,
            max_step: 0.028,
            weight: 10.0,
            inv_inertia: Vec3::new(0.1, 0.1, 0.1),
            velocity: Vec3::ZERO,
            rot_velocity: Vec3::ZERO,
            friction: 0.45,
            bounce: 1.01,
            contact_reach: 0.04,
            stiffness: 1250.0,
            gravity_force: Vec3::new(0.0, -100.0, 0.0),
            gravity: 10.0,
            unknown_258: 0.0,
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

    /// `C_PhThing::Init` (`0x459fd0`).
    pub fn init<W: PhysicsWorld>(&mut self, frame: FrameId, world: &mut W) -> bool {
        if !self.actor.init(frame, world) {
            return false;
        }
        self.actor.pos = world.frame_world_pos(frame);
        self.matrix = world.frame_matrix(frame);
        self.inv_matrix = self.matrix;
        self.inv_matrix.invert();
        self.rot_matrix = self.matrix;
        self.rot_matrix.zero_translation();
        self.inv_rot_matrix = self.inv_matrix;
        self.inv_rot_matrix.zero_translation();
        self.dir_x = self.matrix.row(0);
        self.dir_y = self.matrix.row(1);
        self.actor.dir = self.matrix.row(2);
        world.debustize_frame(frame);
        true
    }

    /// `C_PhThing::GameInit` (`0x45a120`).
    pub fn game_init<W: PhysicsWorld>(&mut self, world: &mut W) {
        self.actor.game_init(world);
        if let Some(frm) = self.actor.frame {
            self.matrix = world.frame_matrix(frm);
            self.inv_matrix = self.matrix;
            self.inv_matrix.invert();
            self.rot_matrix = self.matrix;
            self.rot_matrix.zero_translation();
            self.inv_rot_matrix = self.inv_matrix;
            self.inv_rot_matrix.zero_translation();
            self.dir_x = self.matrix.row(0);
            self.dir_y = self.matrix.row(1);
            self.actor.dir = self.matrix.row(2);
            self.actor.pos = world.frame_world_pos(frm);

            let bbox = world.frame_bbox(frm);
            let sq_max = bbox.max.magnitude2();
            let sq_min = bbox.min.magnitude2();
            let sq = if sq_max > sq_min { sq_max } else { sq_min };
            let sphere_radius = if sq < MRG_ZERO {
                0.0
            } else if (sq - 1.0).abs() < MRG_ZERO {
                1.0
            } else {
                sq.sqrt()
            };

            self.coll = DynamicCollObject {
                id: 0,
                coll_type: DYNCOLL_OBB,
                frame: Some(frm),
                flags: DYNCOLLF_PHTHING,
                bsphere: BSphere {
                    pos: self.actor.pos,
                    radius: sphere_radius,
                },
                bbox,
                matrix: Some(self.matrix),
                inv_matrix: Some(self.inv_matrix),
                owner: self.actor.id,
            };
            self.coll.id = world.dyn_insert(self.coll.clone());
            world.dyn_update(&self.coll);
        }
        self.center = if self.has_center_offset {
            self.center_offset.mul_mat4(&self.matrix)
        } else {
            self.actor.pos
        };
        self.spring_force = 0.0;
        self.rot_velocity = Vec3::ZERO;
        self.rest_time = 0.0;
        self.contact_pos = Vec3::ZERO;
        self.rest_limit = 0.6;
        self.still_time = 0;
        self.rest_pos = self.actor.pos;
        self.sound = world.create_sound();
        if let Some(snd) = self.sound {
            world.sound_link_to_primary_sector(snd);
            world.sound_set_pos(snd, Vec3::ZERO);
        }
        self.contact_materials = [0; PHTHING_BOX_POINTS];
        self.hit_index = 0;
        self.hit_impulse = 0.0;
        self.hit_sound_time = 0;
        self.time_scale = 1.0;
        self.wake_resets_rest = true;
        if self.velocity.magnitude2() < 0.01 {
            self.actor.set_act_state(ACTSTATE_INACTIVE, world);
        }
    }

    /// `C_PhThing::UpdateImportantVariables` (`0x460220`).
    pub fn update_important_variables<W: PhysicsWorld>(&mut self, world: &W) {
        if let Some(frm) = self.actor.frame {
            self.matrix = world.frame_matrix(frm);
            self.inv_matrix = self.matrix;
            self.inv_matrix.invert();
            self.rot_matrix = self.matrix;
            self.rot_matrix.zero_translation();
            self.inv_rot_matrix = self.inv_matrix;
            self.inv_rot_matrix.zero_translation();
            self.actor.pos = world.frame_world_pos(frm);
            self.center = if self.has_center_offset {
                self.center_offset.mul_mat4(&self.matrix)
            } else {
                self.actor.pos
            };
            self.dir_x = self.matrix.row(0);
            self.dir_y = self.matrix.row(1);
            self.actor.dir = self.matrix.row(2);
        }
    }

    /// Single physics substep (gravity integration and position advance) used by `C_PhThing::AI`.
    fn step_kinematics<W: PhysicsWorld>(&mut self, dt: f32, world: &mut W) {
        if self.weight.abs() >= MRG_ZERO {
            self.velocity += self.gravity_force * (dt / self.weight);
        }
        self.actor.pos += self.velocity * dt;
        if let Some(frm) = self.actor.frame {
            world.frame_set_pos(frm, self.actor.pos);
            world.frame_update(frm);
        }
        self.update_important_variables(world);
    }

    /// `C_PhThing::AI` (`0x45a690`).
    pub fn ai<W: PhysicsWorld>(&mut self, mut time: u32, world: &mut W) {
        if self.rest_time > self.rest_limit || self.still_time > PHTHING_REST_STILL_TIME {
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
        if self.max_step > MRG_ZERO && t > self.max_step {
            let n = ((t / self.max_step) as usize + 1).min(MAX_PHYSICS_SUBSTEPS);
            let sub_dt = t / n as f32;
            for _ in 0..n {
                self.step_kinematics(sub_dt, world);
            }
        } else {
            self.step_kinematics(t, world);
        }
    }

    /// `C_PhThing::Update` (`0x45a7a0`).
    pub fn update<W: PhysicsWorld>(&mut self, mut time: u32, world: &mut W) {
        if time > PHTHING_MAX_TICK {
            time = PHTHING_MAX_TICK;
        } else if time < 1 {
            return;
        }
        let dt = time as f32 * 0.001;
        if !self.actor.net_direct {
            if self.velocity.magnitude() < 0.3 && self.rot_velocity.magnitude() < 0.1 {
                self.rest_time += dt;
            } else {
                self.rest_time = 0.0;
            }
            let dx = self.actor.pos.x - self.rest_pos.x;
            let dy = self.actor.pos.y - self.rest_pos.y;
            let dz = self.actor.pos.z - self.rest_pos.z;
            let d2 = dy * dy + dz * dz + dx * dx;
            if d2 < 0.04 {
                self.still_time = self.still_time.saturating_add(time);
            } else {
                self.still_time = 0;
                self.rest_pos = self.actor.pos;
            }
            if self.rest_time <= self.rest_limit && self.still_time <= PHTHING_REST_STILL_TIME {
                let mut i = self.surr_acts.len();
                while i > 0 {
                    i -= 1;
                    self.surr_acts[i].time -= time as i32;
                    if self.surr_acts[i].time < 0 {
                        self.surr_acts.remove(i);
                    }
                }
            } else if !self.surr_acts.is_empty() {
                for entry in self.surr_acts.iter_mut().rev() {
                    let cur = world.actor_world_pos(entry.actor_id);
                    if (entry.pos - cur).magnitude2() > 1.6e-5 {
                        entry.pos = cur;
                        self.rest_time = 0.0;
                        self.still_time = 0;
                        break;
                    }
                }
            } else {
                self.actor.set_act_state(ACTSTATE_INACTIVE, world);
            }
            if self.velocity.y < -85.0 {
                self.actor.set_act_state(ACTSTATE_NONE, world);
            }
        }
        if let Some(frm) = self.actor.frame {
            world.frame_update(frm);
            world.set_frame_sector(frm);
        }
        self.update_important_variables(world);
        self.coll.bsphere.pos = self.actor.pos;
        world.dyn_update(&self.coll);

        if let Some(snd) = self.sound {
            if self.hit_sound >= 0 {
                self.hit_sound_time = self.hit_sound_time.saturating_add(time);
                let playing = world.sound_is_playing(snd);
                let lo = self.weight * 0.4;
                let hi = self.weight * 5.6;
                let mat_id = self
                    .contact_materials
                    .get(self.hit_index as usize)
                    .copied()
                    .unwrap_or(0) as usize;
                let can_play = !(playing && self.hit_sound_time <= PHTHING_HIT_SOUND_TIME)
                    && self.hit_impulse > lo
                    && mat_id > 0
                    && mat_id < world.num_materials()
                    && (self.hit_sound_restart || !world.sound_is_playing(snd));
                if can_play {
                    world.sound_set_on(snd, false);
                    if let Some(snd_id) = world.material_hit_sound(mat_id, self.hit_sound) {
                        if world.sound_construct(snd, snd_id) {
                            world.sound_set_on(snd, true);
                            let volume = if self.hit_impulse > hi || (hi - lo).abs() < MRG_ZERO {
                                1.0
                            } else {
                                (self.hit_impulse - lo) / (hi - lo) * 0.8 + 0.19
                            };
                            world.sound_set_volume(snd, volume);
                            world.sound_set_pos(snd, self.hit_point);
                        }
                    }
                    self.hit_sound_time = 0;
                }
            }
        }
        self.hit_impulse = 0.0;
        self.hit_index = 0;
    }

    /// `C_PhThing::ExternalImpuls` (`0x460000`).
    pub fn external_impuls<W: PhysicsWorld>(&mut self, impuls: Vec3, point: Vec3, world: &mut W) {
        self.actor.set_act_state(ACTSTATE_ACTIVE, world);
        self.still_time = 0;
        self.rest_time = 0.0;
        if self.weight.abs() < MRG_ZERO {
            return;
        }
        let r = point - self.center;
        self.velocity += impuls * (1.0 / self.weight);
        let t = r
            .cross(impuls)
            .rotate_by_mat4(&self.inv_rot_matrix)
            .mul_component(self.inv_inertia)
            .rotate_by_mat4(&self.rot_matrix);
        self.rot_velocity -= t;
    }

    /// `C_PhThing::Collision` (`0x45f520`).
    pub fn collision<W: PhysicsWorld>(&mut self, event: &CollisionEvent, world: &mut W) -> bool {
        self.actor.set_act_state(ACTSTATE_ACTIVE, world);
        self.still_time = 0;
        self.rest_time = 0.0;
        if self.weight.abs() < MRG_ZERO {
            return true;
        }
        let rel = event.point - self.center;
        let impuls = event.vel * 1.1;
        let inv_weight = 1.0 / self.weight;
        self.velocity += impuls * inv_weight;
        let torque = rel
            .cross(impuls)
            .rotate_by_mat4(&self.inv_rot_matrix)
            .mul_component(self.inv_inertia)
            .rotate_by_mat4(&self.rot_matrix);
        self.rot_velocity -= torque;
        let speed = event.vel.magnitude();
        if self.material >= 0 && speed > self.hit_impulse {
            self.hit_index = 0;
            self.hit_impulse = speed;
            self.contact_materials[0] = (self.material as u32).min(u16::MAX as u32) as u16;
            self.hit_point = event.point;
        }
        true
    }

    /// `C_PhThing::Hit` (`0x45f760`).
    pub fn hit<W: PhysicsWorld>(&mut self, event: &HitEvent, world: &mut W) -> bool {
        self.actor.set_act_state(ACTSTATE_ACTIVE, world);
        self.still_time = 0;
        self.rest_time = 0.0;
        match event.hit_type {
            HIT_SHOT => {
                let impuls = event.dir.normalized() * (event.force * 0.5);
                self.external_impuls(impuls, event.pos, world);
            }
            HIT_EXPLOSION => {
                let impuls = (self.center - event.pos).normalized() * event.force;
                let mut p = self.center;
                if self.dir_y.dot(impuls) > 0.0 {
                    p += self.dir_y * 0.025;
                } else {
                    p -= self.dir_y * 0.025;
                }
                if event.dir.dot(impuls) > 0.0 {
                    p -= event.dir * 0.06;
                } else {
                    p += event.dir * 0.06;
                }
                if self.dir_x.dot(impuls) > 0.0 {
                    p -= self.dir_x * 0.04;
                } else {
                    p += self.dir_x * 0.04;
                }
                self.external_impuls(impuls, p, world);
            }
            HIT_STROKE => {
                let impuls = event.dir.normalized() * (event.force * 2.0);
                self.external_impuls(impuls, event.pos, world);
            }
            _ => {}
        }
        true
    }

    /// `C_PhThing::SaveGameGetSize` (`0x004603b0`, RVA `0x603b0`, `C_PhThings.cpp:1124`).
    pub const fn save_game_get_size(&self) -> usize {
        self.actor.save_game_get_size() + PHTHING_SAVEGAME_SIZE
    }

    /// `C_PhThing::SaveGameSave` (`0x004603c0`, RVA `0x603c0`, `C_PhThings.cpp:1131`).
    ///
    /// Writes `S_actor_savegame` (13 bytes) followed by packed `S_phthing_savegame` (211 bytes, `0xd3`).
    pub fn save_game_save<W: PhysicsWorld>(
        &self,
        buf: &mut [u8],
        cursor: &mut usize,
        world: &W,
    ) -> bool {
        if !self.actor.save_game_save(buf, cursor, world) {
            return false;
        }
        let base = *cursor;
        if buf.len() < base + PHTHING_SAVEGAME_SIZE {
            return false;
        }
        let Some(slice) = buf.get_mut(base..base + PHTHING_SAVEGAME_SIZE) else {
            return false;
        };
        slice.fill(0);

        let frame_pos = self
            .actor
            .frame
            .map(|f| world.frame_pos(f))
            .unwrap_or(self.actor.pos);
        let frame_rot = self
            .actor
            .frame
            .map(|f| world.frame_rot(f))
            .unwrap_or(Quat::IDENTITY);

        let ok = write_u16_at(buf, base, PHTHING_SAVEGAME_VERSION)
            && write_vec3_at(buf, base + 0x02, frame_pos)
            && write_vec3_at(buf, base + 0x0e, self.center_offset)
            && write_quat_at(buf, base + 0x1a, frame_rot)
            && write_i32_at(buf, base + 0x2a, self.thing_type)
            && write_u8_at(buf, base + 0x2e, 1)
            && write_f32_at(buf, base + 0x2f, self.max_step)
            && write_f32_at(buf, base + 0x33, self.weight)
            && write_vec3_at(buf, base + 0x37, self.inv_inertia)
            // 0x43..0x83: 64-byte uninitialized_matrix left zeroed deterministically in safe Rust
            && write_vec3_at(buf, base + 0x83, self.velocity)
            && write_vec3_at(buf, base + 0x8f, self.rot_velocity)
            && write_f32_at(buf, base + 0x9b, self.friction)
            && write_f32_at(buf, base + 0x9f, self.bounce)
            && write_f32_at(buf, base + 0xa3, self.contact_reach)
            && write_f32_at(buf, base + 0xa7, self.stiffness)
            && write_f32_at(buf, base + 0xab, self.unknown_258)
            && write_f32_at(buf, base + 0xaf, self.width)
            && write_f32_at(buf, base + 0xb3, self.radius)
            && write_f32_at(buf, base + 0xb7, self.rolling_friction)
            && write_f32_at(buf, base + 0xbb, self.spring_force)
            && write_vec3_at(buf, base + 0xbf, self.contact_pos)
            && write_f32_at(buf, base + 0xcb, self.contact_reach)
            && write_f32_at(buf, base + 0xcf, self.rest_time);
        if ok {
            *cursor = base + PHTHING_SAVEGAME_SIZE;
        }
        ok
    }

    /// `C_PhThing::SaveGameLoad` (`0x004605a0`, RVA `0x605a0`, `C_PhThings.cpp:1167`).
    pub fn save_game_load<W: PhysicsWorld>(
        &mut self,
        buf: &[u8],
        cursor: &mut usize,
        world: &mut W,
    ) -> bool {
        if !self.actor.save_game_load(buf, cursor, world) {
            return false;
        }
        let base = *cursor;
        let Some(version) = read_u16_at(buf, base) else {
            return false;
        };
        if version != PHTHING_SAVEGAME_VERSION {
            return false;
        }
        let Some(saved_pos) = read_vec3_at(buf, base + 0x02) else {
            return false;
        };
        let Some(center_offset) = read_vec3_at(buf, base + 0x0e) else {
            return false;
        };
        let Some(saved_rot) = read_quat_at(buf, base + 0x1a) else {
            return false;
        };
        let Some(thing_type) = read_i32_at(buf, base + 0x2a) else {
            return false;
        };
        let Some(max_step) = read_f32_at(buf, base + 0x2f) else {
            return false;
        };
        let Some(weight) = read_f32_at(buf, base + 0x33) else {
            return false;
        };
        let Some(inv_inertia) = read_vec3_at(buf, base + 0x37) else {
            return false;
        };
        let Some(velocity) = read_vec3_at(buf, base + 0x83) else {
            return false;
        };
        let Some(rot_velocity) = read_vec3_at(buf, base + 0x8f) else {
            return false;
        };
        let Some(friction) = read_f32_at(buf, base + 0x9b) else {
            return false;
        };
        let Some(bounce) = read_f32_at(buf, base + 0x9f) else {
            return false;
        };
        let Some(contact_reach) = read_f32_at(buf, base + 0xa3) else {
            return false;
        };
        let Some(stiffness) = read_f32_at(buf, base + 0xa7) else {
            return false;
        };
        let Some(unknown_258) = read_f32_at(buf, base + 0xab) else {
            return false;
        };
        let Some(width) = read_f32_at(buf, base + 0xaf) else {
            return false;
        };
        let Some(radius) = read_f32_at(buf, base + 0xb3) else {
            return false;
        };
        let Some(rolling_friction) = read_f32_at(buf, base + 0xb7) else {
            return false;
        };
        let Some(spring_force) = read_f32_at(buf, base + 0xbb) else {
            return false;
        };
        let Some(contact_pos) = read_vec3_at(buf, base + 0xbf) else {
            return false;
        };
        let Some(rest_time) = read_f32_at(buf, base + 0xcf) else {
            return false;
        };

        if let Some(frm) = self.actor.frame {
            world.frame_set_pos(frm, saved_pos);
            world.frame_set_rot(frm, saved_rot);
            world.frame_update(frm);
            self.actor.pos = world.frame_pos(frm);
            self.matrix = world.frame_matrix(frm);
        } else {
            self.actor.pos = saved_pos;
            self.matrix = Mat4::from_pos_rot(saved_pos, saved_rot);
        }

        self.center_offset = center_offset;
        self.thing_type = thing_type;
        self.max_step = max_step;
        self.weight = weight;
        self.inv_inertia = inv_inertia;
        self.velocity = velocity;
        self.rot_velocity = rot_velocity;
        self.friction = friction;
        self.bounce = bounce;
        self.contact_reach = contact_reach;
        self.stiffness = stiffness;
        self.unknown_258 = unknown_258;
        self.width = width;
        self.radius = radius;
        self.rolling_friction = rolling_friction;
        self.spring_force = spring_force;
        self.contact_pos = contact_pos;
        self.contact_dist = contact_reach;
        self.rest_time = rest_time;
        *cursor = base + PHTHING_SAVEGAME_SIZE;

        self.inv_matrix = self.matrix;
        self.inv_matrix.invert();
        self.rot_matrix = self.matrix;
        self.rot_matrix.zero_translation();
        self.inv_rot_matrix = self.inv_matrix;
        self.inv_rot_matrix.zero_translation();
        self.dir_x = self.matrix.row(0);
        self.dir_y = self.matrix.row(1);
        self.actor.dir = self.matrix.row(2);
        self.gravity_force = Vec3::new(0.0, -1.0, 0.0) * self.weight * self.gravity;
        self.center = if self.has_center_offset {
            self.center_offset.mul_mat4(&self.matrix)
        } else {
            self.actor.pos
        };
        self.coll.bsphere.pos = self.actor.pos;
        world.dyn_update(&self.coll);
        true
    }
}

// ============================================================================
// Part 3: `C_crash_obj` (`game/actors/C_crash_obj.cpp` & `.h`, 8 target functions)
// ============================================================================

/// Faithful port of `C_crash_obj` (`game/actors/C_crash_obj.h` & `.cpp`).
#[derive(Debug, Clone, PartialEq)]
pub struct CrashObj {
    pub ph: PhThing,
    pub flags: u32,
    pub health: f32,
    pub piece_weight: f32,
    pub crash_number: u8,
    pub model_name: Option<String>,
    pub crash_dir: Vec3,
    pub crash_pos: Vec3,
    pub power: f32,
    pub particle: u8,
    pub material_id: u8,
    pub has_physics: bool,
}

impl CrashObj {
    /// Constructor defaults (`C_crash_obj::C_crash_obj`, `0x431b40`).
    pub fn new(id: ActorId) -> Self {
        Self {
            ph: PhThing::new(id, ACTOR_CRASH_OBJ),
            flags: 0,
            health: 0.0,
            piece_weight: 10.0,
            crash_number: 0,
            model_name: None,
            crash_dir: Vec3::ZERO,
            crash_pos: Vec3::ZERO,
            power: 0.0,
            particle: 0,
            material_id: 0,
            has_physics: true,
        }
    }

    /// `C_crash_obj::AI` (`0x00431be0`, RVA `0x31be0`, `C_crash_obj.cpp:267`).
    pub fn ai<W: CrashObjWorld>(&mut self, time: u32, world: &mut W) {
        if (self.flags & CRASHF_DESTROY) != 0 {
            world.invalidate_actor(self.ph.actor.id, false);
            world.remove_temporary_actor(self.ph.actor.id);
            return;
        }
        if (self.flags & CRASHF_HEALTH) != 0 && self.health < 0.0 {
            let pos = self
                .ph
                .actor
                .frame
                .map(|f| world.frame_world_pos(f))
                .unwrap_or(self.ph.actor.pos);
            if (self.flags & CRASHF_FIRE) != 0 {
                let fire = FireSpawn {
                    pos,
                    owner: None,
                    duration_ms: 5000,
                    radius: 2.0,
                    damage: 100.0,
                    sound: true,
                };
                world.new_fire(&fire);
            }
            if (self.flags & CRASHF_EXPLODE) != 0 {
                let expl = ExplosionSpawn {
                    owner: self.ph.actor.id,
                    pos,
                    radius: 10.0,
                    power: 50.0,
                    damage_actors: true,
                    big: false,
                    sound: true,
                    sound_id: SOUND_EXPLOSION,
                };
                world.new_explosion(&expl);
            }
            if (self.flags & CRASHF_GLASS) != 0 {
                if let Some(frm) = self.ph.actor.frame {
                    world.break_glass(frm, Vec3::ZERO, "lustr1.wav", false);
                }
            }
            if (self.flags & CRASHF_SPARKS) != 0 {
                let flash = FlashInit {
                    pos,
                    dir: Vec3::UNIT_Y,
                    count: world.rnd(10) + 20,
                    dir_spread: 1.0,
                    speed_max: 8.0,
                    speed_min: 4.0,
                    time_max: 0.25,
                    time_min: 0.1,
                };
                world.generate_flash(&flash);
            }
            if (self.flags & CRASHF_DEBRIS) != 0 {
                let debris = DebrisInit {
                    pos,
                    count: 20,
                    scale_min: 0.05,
                    scale_max: 0.9,
                    speed: 6.0,
                    dir: Vec3::new(0.5, 0.5, 0.5),
                };
                world.generate_debris(&debris);
            }
            if (self.flags & CRASHF_MODEL) != 0 {
                if let Some(ref base_name) = self.model_name {
                    self.crash_number = self.crash_number.wrapping_add(1);
                    let req = CrashActorsRequest {
                        frame: self.ph.actor.frame,
                        pos: self.crash_pos,
                        dir: self.crash_dir,
                        power: self.power,
                        model_name: format!("{}{}.i3d", base_name, self.crash_number),
                        numbered: true,
                        number: self.crash_number,
                        levels: 0,
                        all_roots: false,
                        physics: true,
                    };
                    world.create_crash_actors(&req);
                }
            }
            if world.particles_option() >= OPTION_HIGH && (self.flags & CRASHF_PARTICLE) != 0 {
                let dir = self
                    .ph
                    .actor
                    .frame
                    .map(|f| world.frame_world_dir(f))
                    .unwrap_or(self.ph.actor.dir);
                let p_pos = self
                    .ph
                    .actor
                    .frame
                    .map(|f| world.frame_world_pos(f))
                    .unwrap_or(self.ph.actor.pos);
                let spawn = ParticleSpawn {
                    particle_id: self.particle as i32,
                    pos: p_pos,
                    dir,
                    flags: 0,
                    frame: None,
                };
                world.create_particle(&spawn);
            }
            world.invalidate_actor(self.ph.actor.id, false);
            world.remove_temporary_actor(self.ph.actor.id);
        } else {
            self.ph.ai(time, world);
        }
    }

    /// `C_crash_obj::SaveGameGetSize` (`0x004320a0`, RVA `0x320a0`, `C_crash_obj.cpp:346`).
    ///
    /// Delegates directly to `C_actor::SaveGameGetSize` (not `C_PhThing`).
    pub const fn save_game_get_size(&self) -> usize {
        self.ph.actor.save_game_get_size()
    }

    /// `C_crash_obj::SaveGameSave` (`0x004320b0`, RVA `0x320b0`, `C_crash_obj.cpp:352`).
    pub fn save_game_save<W: CrashObjWorld>(
        &self,
        buf: &mut [u8],
        cursor: &mut usize,
        world: &W,
    ) -> bool {
        self.ph.actor.save_game_save(buf, cursor, world)
    }

    /// `C_crash_obj::SaveGameLoad` (`0x004320d0`, RVA `0x320d0`, `C_crash_obj.cpp:358`).
    pub fn save_game_load<W: CrashObjWorld>(
        &mut self,
        buf: &[u8],
        cursor: &mut usize,
        world: &mut W,
    ) -> bool {
        self.ph.actor.save_game_load(buf, cursor, world)
    }

    /// `C_crash_obj::GameInit` (`0x00432460`, RVA `0x32460`, `C_crash_obj.cpp:492`).
    pub fn game_init<W: CrashObjWorld>(&mut self, crash_obj_count: &mut i32, world: &mut W) {
        self.ph.game_init(world);
        *crash_obj_count += 1;
    }

    /// `C_crash_obj::Collision` (`0x004324c0`, RVA `0x324c0`, `C_crash_obj.cpp:513`).
    pub fn collision<W: CrashObjWorld>(&mut self, event: &CollisionEvent, world: &mut W) -> bool {
        let length = event.vel.magnitude();
        if (self.flags & CRASHF_HEALTH) != 0 {
            self.health -= length;
        }
        self.crash_dir = event.vel;
        self.crash_pos = -event.vel;
        self.power = length;
        if self.has_physics {
            return self.ph.collision(event, world);
        }
        if (self.flags & CRASHF_HEALTH) != 0 && self.health < 0.0 {
            self.ph.actor.set_act_state(ACTSTATE_ACTIVE, world);
        }
        false
    }

    /// `C_crash_obj::Hit` (`0x004325f0`, RVA `0x325f0`, `C_crash_obj.cpp:530`).
    pub fn hit<W: CrashObjWorld>(&mut self, event: &HitEvent, world: &mut W) -> bool {
        if (self.flags & CRASHF_HEALTH) != 0 {
            self.health -= event.force;
        }
        self.crash_dir = event.dir;
        self.crash_pos = event.pos - event.dir;
        self.power = event.force;
        if self.has_physics {
            return self.ph.hit(event, world);
        }
        if (self.flags & CRASHF_HEALTH) != 0 && self.health < 0.0 {
            self.ph.actor.set_act_state(ACTSTATE_ACTIVE, world);
        }
        true
    }

    /// `C_crash_obj::GetMaterialID` (`0x00432870`, RVA `0x32870`, `C_crash_obj.h:54`).
    pub const fn get_material_id(&self, _frame: Option<FrameId>) -> i32 {
        self.material_id as i32
    }
}

// ============================================================================
// Part 4: `C_public_physics` (`game/actors/C_public_physics.cpp`, 6 target functions)
// ============================================================================

/// Faithful port of `C_public_physics` (`game/actors/C_public_physics.h` & `.cpp`).
#[derive(Debug, Clone, PartialEq)]
pub struct PublicPhysics {
    pub ph: PhThing,
}

impl PublicPhysics {
    /// Constructor defaults (`C_public_physics::C_public_physics`, `0x47c3a0`).
    pub fn new(id: ActorId) -> Self {
        Self {
            ph: PhThing::new(id, ACTOR_PUBLIC_PHYSICS),
        }
    }

    /// `C_public_physics::AI` (`0x00443650`, RVA `0x43650`, `C_public_physics.cpp:26`, folded).
    pub fn ai<W: PublicPhysicsWorld>(&mut self, time: u32, world: &mut W) {
        self.ph.ai(time, world);
    }

    /// `C_public_physics::Update` (`0x00432090`, RVA `0x32090`, `C_public_physics.cpp:32`, folded).
    pub fn update<W: PublicPhysicsWorld>(&mut self, time: u32, world: &mut W) {
        self.ph.update(time, world);
    }

    /// `C_public_physics::Init` (`0x00443850`, RVA `0x43850`, `C_public_physics.cpp:44`, folded).
    pub fn init<W: PublicPhysicsWorld>(&mut self, frame: FrameId, world: &mut W) -> bool {
        self.ph.init(frame, world)
    }

    /// `C_public_physics::GameInit` (`0x0047c3f0`, RVA `0x7c3f0`, `C_public_physics.cpp:58`).
    ///
    /// Tracks temporary runtime-spawned objects in `spawned_things`; beyond `MAX_SPAWNED_THINGS`
    /// (30), invalidates and removes the oldest tracked object.
    pub fn game_init<W: PublicPhysicsWorld>(
        &mut self,
        spawned_things: &mut Vec<ActorId>,
        world: &mut W,
    ) {
        self.ph.game_init(world);
        self.ph.actor.not_saved = true;
        if let Some(frm) = self.ph.actor.frame {
            world.frame_add_ref(frm);
        }
        if world.game_is_initialized() {
            let my_id = self.ph.actor.id;
            let found = spawned_things.iter().rev().any(|&id| id == my_id);
            if !found {
                spawned_things.push(my_id);
            }
            if spawned_things.len() > MAX_SPAWNED_THINGS {
                if let Some(&oldest) = spawned_things.first() {
                    world.invalidate_actor(oldest, false);
                    world.remove_temporary_actor(oldest);
                    spawned_things.remove(0);
                }
            }
        }
    }

    /// `C_public_physics::Collision` (`0x0047c4f0`, RVA `0x7c4f0`, `C_public_physics.cpp:94`).
    pub fn collision<W: PublicPhysicsWorld>(
        &mut self,
        event: &CollisionEvent,
        world: &mut W,
    ) -> bool {
        self.ph.collision(event, world)
    }

    /// `C_public_physics::Hit` (`0x0047c500`, RVA `0x7c500`, `C_public_physics.cpp:101`).
    pub fn hit<W: PublicPhysicsWorld>(&mut self, event: &HitEvent, world: &mut W) -> bool {
        self.ph.hit(event, world)
    }
}

// ============================================================================
// Unit Tests (covering all 27 ported VC6 functions)
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    #[derive(Debug, Clone)]
    struct MockFrame {
        on: bool,
        pos: Vec3,
        rot: Quat,
        dir: Vec3,
        scale: Vec3,
        frame_type: u32,
        parent: Option<FrameId>,
        bbox: BBox,
        ref_count: u32,
        actor: Option<ActorId>,
        children: HashMap<String, FrameId>,
        debustized: bool,
        updates: u32,
    }

    impl Default for MockFrame {
        fn default() -> Self {
            Self {
                on: true,
                pos: Vec3::ZERO,
                rot: Quat::IDENTITY,
                dir: Vec3::UNIT_Z,
                scale: Vec3::new(1.0, 1.0, 1.0),
                frame_type: FRAME_MODEL,
                parent: None,
                bbox: BBox {
                    min: Vec3::new(-1.0, -1.0, -1.0),
                    max: Vec3::new(1.0, 1.0, 1.0),
                },
                ref_count: 1,
                actor: None,
                children: HashMap::new(),
                debustized: false,
                updates: 0,
            }
        }
    }

    #[derive(Debug, Clone, Default)]
    struct MockSound {
        sound_id: i32,
        on: bool,
        looping: bool,
        volume: f32,
        frequency: f32,
        velocity: Vec3,
        pos: Vec3,
        in_sector: bool,
        released: bool,
    }

    #[derive(Debug, Clone)]
    struct MockWebNode {
        id: i32,
        pos: Vec3,
        conns: Vec<WebConn>,
    }

    #[derive(Default)]
    struct MockWorld {
        frames: HashMap<FrameId, MockFrame>,
        sounds: HashMap<SoundId, MockSound>,
        next_sound_id: SoundId,
        colls: HashMap<CollId, DynamicCollObject>,
        next_coll_id: CollId,
        erased_colls: Vec<CollId>,
        updated_colls: Vec<CollId>,
        web_nodes: Vec<MockWebNode>,
        active_actors: Vec<ActiveActorInfo>,
        actor_positions: HashMap<ActorId, Vec3>,
        collision_events: Vec<(ActorId, CollisionEvent)>,
        hit_events: Vec<(ActorId, HitEvent)>,
        flashes: Vec<FlashInit>,
        debris: Vec<DebrisInit>,
        particles_created: Vec<(i32, ParticleSpawn)>,
        particles_destroyed: Vec<i32>,
        next_particle_handle: i32,
        fires: Vec<FireSpawn>,
        explosions: Vec<ExplosionSpawn>,
        glass_breaks: Vec<(FrameId, String)>,
        crash_requests: Vec<CrashActorsRequest>,
        invalidated_actors: Vec<(ActorId, bool)>,
        removed_temp_actors: Vec<ActorId>,
        sphere_hit: Option<SphereSweepHit>,
        game_effects: i32,
        particles_opt: i32,
        rnd_value: u32,
        indicator_flags: u32,
        refulling_value: f32,
        act_state_changes: u32,
        game_initialized: bool,
        sound_construct_succeeds: bool,
        material_sounds: HashMap<(usize, i32), i32>,
        num_mats: usize,
    }

    impl MockWorld {
        fn new() -> Self {
            Self {
                next_sound_id: 1,
                next_coll_id: 1,
                next_particle_handle: 100,
                game_effects: OPTION_HIGH,
                particles_opt: OPTION_HIGH,
                rnd_value: 5,
                game_initialized: true,
                sound_construct_succeeds: true,
                num_mats: 64,
                ..Self::default()
            }
        }

        fn add_frame(&mut self, id: FrameId, frame: MockFrame) {
            self.frames.insert(id, frame);
        }
    }

    impl ActorWorld for MockWorld {
        fn frame_is_on(&self, frame: FrameId) -> bool {
            self.frames.get(&frame).is_some_and(|f| f.on)
        }
        fn frame_set_on(&mut self, frame: FrameId, on: bool) {
            if let Some(f) = self.frames.get_mut(&frame) {
                f.on = on;
            }
        }
        fn frame_pos(&self, frame: FrameId) -> Vec3 {
            self.frames
                .get(&frame)
                .map(|f| f.pos)
                .unwrap_or(Vec3::ZERO)
        }
        fn frame_set_pos(&mut self, frame: FrameId, pos: Vec3) {
            if let Some(f) = self.frames.get_mut(&frame) {
                f.pos = pos;
            }
        }
        fn frame_rot(&self, frame: FrameId) -> Quat {
            self.frames
                .get(&frame)
                .map(|f| f.rot)
                .unwrap_or(Quat::IDENTITY)
        }
        fn frame_set_rot(&mut self, frame: FrameId, rot: Quat) {
            if let Some(f) = self.frames.get_mut(&frame) {
                f.rot = rot;
            }
        }
        fn frame_dir(&self, frame: FrameId) -> Vec3 {
            self.frames
                .get(&frame)
                .map(|f| f.dir)
                .unwrap_or(Vec3::UNIT_Z)
        }
        fn frame_set_dir(&mut self, frame: FrameId, dir: Vec3, roll: f32) {
            if let Some(f) = self.frames.get_mut(&frame) {
                f.dir = dir.normalized();
                f.rot = Quat::from_dir(dir, roll);
            }
        }
        fn frame_world_pos(&self, frame: FrameId) -> Vec3 {
            self.frame_pos(frame)
        }
        fn frame_world_dir(&self, frame: FrameId) -> Vec3 {
            self.frame_dir(frame)
        }
        fn frame_world_scale(&self, frame: FrameId) -> Vec3 {
            self.frames
                .get(&frame)
                .map(|f| f.scale)
                .unwrap_or(Vec3::new(1.0, 1.0, 1.0))
        }
        fn frame_matrix(&self, frame: FrameId) -> Mat4 {
            let f = self.frames.get(&frame);
            let pos = f.map(|x| x.pos).unwrap_or(Vec3::ZERO);
            let rot = f.map(|x| x.rot).unwrap_or(Quat::IDENTITY);
            let scale = f.map(|x| x.scale).unwrap_or(Vec3::new(1.0, 1.0, 1.0));
            let mut m = Mat4::from_pos_rot(pos, rot);
            m.set_row(0, m.row(0) * scale.x);
            m.set_row(1, m.row(1) * scale.y);
            m.set_row(2, m.row(2) * scale.z);
            m
        }
        fn frame_local_matrix(&self, frame: FrameId) -> Mat4 {
            self.frame_matrix(frame)
        }
        fn frame_update(&mut self, frame: FrameId) {
            if let Some(f) = self.frames.get_mut(&frame) {
                f.updates += 1;
            }
        }
        fn frame_parent(&self, frame: FrameId) -> Option<FrameId> {
            self.frames.get(&frame).and_then(|f| f.parent)
        }
        fn frame_link_to(&mut self, frame: FrameId, parent: Option<FrameId>, _flags: u32) {
            if let Some(f) = self.frames.get_mut(&frame) {
                f.parent = parent;
            }
        }
        fn frame_type(&self, frame: FrameId) -> u32 {
            self.frames.get(&frame).map(|f| f.frame_type).unwrap_or(0)
        }
        fn frame_find_child(&self, parent: FrameId, name: &str) -> Option<FrameId> {
            self.frames
                .get(&parent)
                .and_then(|f| f.children.get(name).copied())
        }
        fn frame_bbox(&self, frame: FrameId) -> BBox {
            self.frames
                .get(&frame)
                .map(|f| f.bbox)
                .unwrap_or_default()
        }
        fn frame_add_ref(&mut self, frame: FrameId) {
            if let Some(f) = self.frames.get_mut(&frame) {
                f.ref_count += 1;
            }
        }
        fn frame_release(&mut self, frame: FrameId) {
            if let Some(f) = self.frames.get_mut(&frame) {
                f.ref_count = f.ref_count.saturating_sub(1);
            }
        }
        fn debustize_frame(&mut self, frame: FrameId) {
            if let Some(f) = self.frames.get_mut(&frame) {
                f.debustized = true;
            }
        }
        fn primary_sector(&self) -> Option<FrameId> {
            Some(999)
        }
        fn set_frame_sector(&mut self, _frame: FrameId) {}
        fn set_frame_sector_pos(&mut self, _frame: FrameId, _pos: Vec3) {}
        fn frame_actor(&self, frame: FrameId) -> Option<ActorId> {
            self.frames.get(&frame).and_then(|f| f.actor)
        }
        fn set_frame_actor(&mut self, frame: FrameId, actor: Option<ActorId>) {
            if let Some(f) = self.frames.get_mut(&frame) {
                f.actor = actor;
            }
        }
        fn mark_act_state_changed(&mut self) {
            self.act_state_changes += 1;
        }
    }

    impl AirplaneWorld for MockWorld {
        fn dyn_insert(&mut self, mut obj: DynamicCollObject) -> CollId {
            let id = self.next_coll_id;
            self.next_coll_id += 1;
            obj.id = id;
            self.colls.insert(id, obj);
            id
        }
        fn dyn_update(&mut self, obj: &DynamicCollObject) {
            self.updated_colls.push(obj.id);
            self.colls.insert(obj.id, obj.clone());
        }
        fn dyn_erase(&mut self, coll_id: CollId) {
            self.erased_colls.push(coll_id);
            self.colls.remove(&coll_id);
        }
        fn test_sphere_b(&mut self, _query: &SphereSweepQuery) -> Option<SphereSweepHit> {
            self.sphere_hit
        }
        fn create_sound(&mut self) -> Option<SoundId> {
            let id = self.next_sound_id;
            self.next_sound_id += 1;
            self.sounds.insert(id, MockSound::default());
            Some(id)
        }
        fn sound_construct(&mut self, sound: SoundId, sound_id: i32) -> bool {
            if !self.sound_construct_succeeds {
                return false;
            }
            if let Some(s) = self.sounds.get_mut(&sound) {
                s.sound_id = sound_id;
            }
            true
        }
        fn sound_release(&mut self, sound: SoundId) {
            if let Some(s) = self.sounds.get_mut(&sound) {
                s.released = true;
            }
        }
        fn sound_set_on(&mut self, sound: SoundId, on: bool, _restart: bool) {
            if let Some(s) = self.sounds.get_mut(&sound) {
                s.on = on;
            }
        }
        fn sound_is_on(&self, sound: SoundId) -> bool {
            self.sounds.get(&sound).is_some_and(|s| s.on)
        }
        fn sound_set_loop(&mut self, sound: SoundId, looping: bool) {
            if let Some(s) = self.sounds.get_mut(&sound) {
                s.looping = looping;
            }
        }
        fn sound_link_to(&mut self, _sound: SoundId, _frame: FrameId) {}
        fn sound_add_to_primary_sector(&mut self, sound: SoundId) {
            if let Some(s) = self.sounds.get_mut(&sound) {
                s.in_sector = true;
            }
        }
        fn sound_delete_from_primary_sector(&mut self, sound: SoundId) {
            if let Some(s) = self.sounds.get_mut(&sound) {
                s.in_sector = false;
            }
        }
        fn sound_set_volume(&mut self, sound: SoundId, volume: f32) {
            if let Some(s) = self.sounds.get_mut(&sound) {
                s.volume = volume;
            }
        }
        fn sound_set_frequency(&mut self, sound: SoundId, freq: f32) {
            if let Some(s) = self.sounds.get_mut(&sound) {
                s.frequency = freq;
            }
        }
        fn sound_set_velocity(&mut self, sound: SoundId, vel: Vec3) {
            if let Some(s) = self.sounds.get_mut(&sound) {
                s.velocity = vel;
            }
        }
        fn create_particle(&mut self, spawn: &ParticleSpawn) -> i32 {
            let h = self.next_particle_handle;
            self.next_particle_handle += 1;
            self.particles_created.push((h, *spawn));
            h
        }
        fn destroy_particle(&mut self, handle: i32) {
            self.particles_destroyed.push(handle);
        }
        fn game_effects_option(&self) -> i32 {
            self.game_effects
        }
        fn rnd(&mut self, limit: u32) -> u32 {
            if limit == 0 {
                0
            } else {
                self.rnd_value % limit
            }
        }
        fn generate_flash(&mut self, init: &FlashInit) {
            self.flashes.push(*init);
        }
        fn set_refulling_indicator(&mut self, value: f32) {
            self.refulling_value = value;
        }
        fn set_indicator_flag(&mut self, flag: u32) {
            self.indicator_flags |= flag;
        }
        fn clear_indicator_flag(&mut self, flag: u32) {
            self.indicator_flags &= !flag;
        }
        fn web_num_nodes(&self) -> usize {
            self.web_nodes.len()
        }
        fn web_node_id(&self, idx: usize) -> Option<i32> {
            self.web_nodes.get(idx).map(|n| n.id)
        }
        fn web_node_pos(&self, idx: usize) -> Option<Vec3> {
            self.web_nodes.get(idx).map(|n| n.pos)
        }
        fn web_node_conns(&self, idx: usize) -> Vec<WebConn> {
            self.web_nodes
                .get(idx)
                .map(|n| n.conns.clone())
                .unwrap_or_default()
        }
        fn active_actors(&self) -> Vec<ActiveActorInfo> {
            self.active_actors.clone()
        }
        fn notify_actor_collision(&mut self, target: ActorId, event: &CollisionEvent) {
            self.collision_events.push((target, *event));
        }
        fn notify_actor_hit(&mut self, target: ActorId, event: &HitEvent) {
            self.hit_events.push((target, *event));
        }
    }

    impl PhysicsWorld for MockWorld {
        fn dyn_insert(&mut self, mut obj: DynamicCollObject) -> CollId {
            let id = self.next_coll_id;
            self.next_coll_id += 1;
            obj.id = id;
            self.colls.insert(id, obj);
            id
        }
        fn dyn_update(&mut self, obj: &DynamicCollObject) {
            self.updated_colls.push(obj.id);
            self.colls.insert(obj.id, obj.clone());
        }
        fn dyn_erase(&mut self, coll_id: CollId) {
            self.erased_colls.push(coll_id);
            self.colls.remove(&coll_id);
        }
        fn create_sound(&mut self) -> Option<SoundId> {
            let id = self.next_sound_id;
            self.next_sound_id += 1;
            self.sounds.insert(id, MockSound::default());
            Some(id)
        }
        fn sound_release(&mut self, sound: SoundId) {
            if let Some(s) = self.sounds.get_mut(&sound) {
                s.released = true;
            }
        }
        fn sound_set_on(&mut self, sound: SoundId, on: bool) {
            if let Some(s) = self.sounds.get_mut(&sound) {
                s.on = on;
            }
        }
        fn sound_is_playing(&self, sound: SoundId) -> bool {
            self.sounds.get(&sound).is_some_and(|s| s.on)
        }
        fn sound_construct(&mut self, sound: SoundId, sound_id: i32) -> bool {
            if !self.sound_construct_succeeds {
                return false;
            }
            if let Some(s) = self.sounds.get_mut(&sound) {
                s.sound_id = sound_id;
            }
            true
        }
        fn sound_set_volume(&mut self, sound: SoundId, volume: f32) {
            if let Some(s) = self.sounds.get_mut(&sound) {
                s.volume = volume;
            }
        }
        fn sound_set_pos(&mut self, sound: SoundId, pos: Vec3) {
            if let Some(s) = self.sounds.get_mut(&sound) {
                s.pos = pos;
            }
        }
        fn sound_link_to_primary_sector(&mut self, sound: SoundId) {
            if let Some(s) = self.sounds.get_mut(&sound) {
                s.in_sector = true;
            }
        }
        fn material_hit_sound(&self, material_idx: usize, hit_sound: i32) -> Option<i32> {
            self.material_sounds.get(&(material_idx, hit_sound)).copied()
        }
        fn num_materials(&self) -> usize {
            self.num_mats
        }
        fn actor_world_pos(&self, actor: ActorId) -> Vec3 {
            self.actor_positions
                .get(&actor)
                .copied()
                .unwrap_or(Vec3::ZERO)
        }
    }

    impl CrashObjWorld for MockWorld {
        fn invalidate_actor(&mut self, actor: ActorId, keep: bool) {
            self.invalidated_actors.push((actor, keep));
        }
        fn remove_temporary_actor(&mut self, actor: ActorId) {
            self.removed_temp_actors.push(actor);
        }
        fn new_fire(&mut self, req: &FireSpawn) {
            self.fires.push(*req);
        }
        fn new_explosion(&mut self, req: &ExplosionSpawn) {
            self.explosions.push(*req);
        }
        fn break_glass(&mut self, frame: FrameId, _dir: Vec3, sound_name: &str, _flag: bool) {
            self.glass_breaks.push((frame, sound_name.to_string()));
        }
        fn rnd(&mut self, limit: u32) -> u32 {
            if limit == 0 {
                0
            } else {
                self.rnd_value % limit
            }
        }
        fn generate_flash(&mut self, init: &FlashInit) {
            self.flashes.push(*init);
        }
        fn generate_debris(&mut self, init: &DebrisInit) {
            self.debris.push(*init);
        }
        fn create_crash_actors(&mut self, req: &CrashActorsRequest) {
            self.crash_requests.push(req.clone());
        }
        fn particles_option(&self) -> i32 {
            self.particles_opt
        }
        fn create_particle(&mut self, spawn: &ParticleSpawn) -> i32 {
            let h = self.next_particle_handle;
            self.next_particle_handle += 1;
            self.particles_created.push((h, *spawn));
            h
        }
    }

    impl PublicPhysicsWorld for MockWorld {
        fn game_is_initialized(&self) -> bool {
            self.game_initialized
        }
        fn invalidate_actor(&mut self, actor: ActorId, keep: bool) {
            self.invalidated_actors.push((actor, keep));
        }
        fn remove_temporary_actor(&mut self, actor: ActorId) {
            self.removed_temp_actors.push(actor);
        }
    }

    fn approx_eq(a: f32, b: f32) -> bool {
        (a - b).abs() < 1.0e-4
    }

    fn build_airplane_world() -> (MockWorld, Airplane) {
        let mut world = MockWorld::new();
        let mut root = MockFrame {
            pos: Vec3::new(10.0, 2.0, 20.0),
            dir: Vec3::UNIT_Z,
            ..MockFrame::default()
        };
        root.children.insert("Dummy01".to_string(), 11);
        root.children.insert("Dummy02".to_string(), 12);
        root.children.insert("vrt1".to_string(), 21);
        root.children.insert("on_vrt1".to_string(), 31);
        world.add_frame(1, root);

        world.add_frame(
            11,
            MockFrame {
                frame_type: FRAME_DUMMY,
                pos: Vec3::new(10.0, 2.0, 22.0),
                scale: Vec3::new(2.0, 2.0, 2.0),
                bbox: BBox {
                    min: Vec3::new(-1.0, -0.5, -1.0),
                    max: Vec3::new(1.0, 0.5, 1.0),
                },
                ..MockFrame::default()
            },
        );
        world.add_frame(
            12,
            MockFrame {
                frame_type: FRAME_VISUAL, // Not FRAME_DUMMY -> skipped
                ..MockFrame::default()
            },
        );
        world.add_frame(
            21,
            MockFrame {
                dir: Vec3::new(0.0, 0.0, 1.0),
                ..MockFrame::default()
            },
        );
        world.add_frame(
            31,
            MockFrame {
                dir: Vec3::new(0.0, 0.0, 1.0),
                ..MockFrame::default()
            },
        );

        let mut plane = Airplane::new(50);
        plane.actor.frame = Some(1);
        (world, plane)
    }

    // ------------------------------------------------------------------------
    // Airplane tests (all 10 missing functions)
    // ------------------------------------------------------------------------

    #[test]
    fn airplane_save_and_load_data_roundtrip() {
        let mut src = Airplane::new(1);
        src.acceleration = 7.5;
        src.max_speed = 42.0;
        src.start_speed = 3.5;
        src.turn_factor = 1.25;
        src.pitch_min = 0.7;
        src.pitch_max = 1.9;
        src.sound_ids = [101, 102, 103];
        src.propeller_turn_start = 0.02;
        src.propeller_turn_max = 0.25;
        src.propeller_turn_accel = 0.03;
        src.max_energy = 600.0;
        src.particle_damaged = 11;
        src.particle_destroyed = 12;
        src.propeller_speed = 6.5;
        src.taxi_speed = 11.0;

        let mut writer = ChunkWriter::new();
        assert!(src.save_data(&mut writer));
        assert_eq!(writer.data.len(), 69);
        assert_eq!(writer.data[0], AIRPLANE_DATA_VERSION);

        let mut dst = Airplane::new(2);
        let mut reader = ChunkReader::new(&writer.data);
        assert!(dst.load_data(&mut reader));
        assert_eq!(reader.position(), 69);
        assert!(approx_eq(dst.acceleration, 7.5));
        assert!(approx_eq(dst.max_speed, 42.0));
        assert!(approx_eq(dst.start_speed, 3.5));
        assert!(approx_eq(dst.turn_factor, 1.25));
        assert!(approx_eq(dst.pitch_min, 0.7));
        assert!(approx_eq(dst.pitch_max, 1.9));
        assert_eq!(dst.sound_ids, [101, 102, 103]);
        assert!(approx_eq(dst.propeller_turn_start, 0.02));
        assert!(approx_eq(dst.propeller_turn_max, 0.25));
        assert!(approx_eq(dst.propeller_turn_accel, 0.03));
        assert!(approx_eq(dst.max_energy, 600.0));
        assert_eq!(dst.particle_damaged, 11);
        assert_eq!(dst.particle_destroyed, 12);
        assert!(approx_eq(dst.propeller_speed, 6.5));
        assert!(approx_eq(dst.taxi_speed, 11.0));

        // Truncated chunk fails gracefully without panicking.
        let mut short_reader = ChunkReader::new(&writer.data[..10]);
        assert!(!dst.load_data(&mut short_reader));
    }

    #[test]
    fn airplane_duplicate_from_preserves_vc6_propeller_speed_omission() {
        let mut src = Airplane::new(1);
        src.acceleration = 8.0;
        src.max_speed = 35.0;
        src.start_speed = 2.0;
        src.turn_factor = 0.75;
        src.pitch_min = 0.9;
        src.pitch_max = 1.6;
        src.sound_ids = [10, 20, 30];
        src.propeller_turn_start = 0.05;
        src.propeller_turn_max = 0.3;
        src.propeller_turn_accel = 0.04;
        src.max_energy = 550.0;
        src.particle_damaged = 15;
        src.particle_destroyed = 16;
        src.propeller_speed = 99.0;
        src.taxi_speed = 12.0;

        let mut dst = Airplane::new(2);
        dst.propeller_speed = 5.0;
        dst.duplicate_from(&src);

        assert!(approx_eq(dst.acceleration, 8.0));
        assert!(approx_eq(dst.max_speed, 35.0));
        assert_eq!(dst.sound_ids, [10, 20, 30]);
        assert!(approx_eq(dst.taxi_speed, 12.0));
        // VC6 C_airplane::DuplicateFrom omits propeller_speed.
        assert!(approx_eq(dst.propeller_speed, 5.0));
    }

    #[test]
    fn airplane_game_init_and_game_done() {
        let (mut world, mut plane) = build_airplane_world();
        plane.game_init(&mut world);

        assert_eq!(plane.state, AIRPLANE_STATE_NONE);
        assert!(plane.show_vrt);
        assert!(!plane.show_on_vrt);
        assert!(plane.coll_engine_left.is_some());
        assert!(plane.coll_engine_right.is_some());
        assert!(plane.coll_parts[0].is_some());
        assert!(plane.coll_parts[1].is_none());
        assert_eq!(plane.vrt, vec![21]);
        assert_eq!(plane.on_vrt, vec![31]);
        assert!(world.frame_is_on(21));
        assert!(!world.frame_is_on(31));
        assert_eq!(plane.sound_new, AIRPLANE_SOUND_IDLE);
        assert_eq!(world.indicator_flags & INDF_REFULLING, 0);
        assert!(world.frames.get(&1).is_some_and(|f| f.debustized));

        // Attach smoke particles and flags, then verify GameDone cleans everything up.
        let idle_snd_id = plane.sounds[0].unwrap_or(0);
        if let Some(snd) = world.sounds.get(&idle_snd_id) {
            assert_eq!(snd.sound_id, AIRPLANE_SNDID_IDLE);
            assert!(snd.looping);
            assert!(snd.in_sector);
            assert!(approx_eq(snd.volume, 0.0));
        }
        plane.smoke_particle_left = 77;
        plane.smoke_particle_right = 88;
        plane.actor.act_flags = ACTF_CUTSCENE_PLAY;
        plane.show_damage_indicator(true, &mut world);
        assert_ne!(world.indicator_flags & INDF_REFULLING, 0);
        assert!(approx_eq(world.refulling_value, 1.0));

        plane.game_done(&mut world);
        assert!(plane.coll_engine_left.is_none());
        assert!(plane.coll_engine_right.is_none());
        assert!(plane.coll_parts.iter().all(Option::is_none));
        assert!(plane.sounds.iter().all(Option::is_none));
        assert!(world.sounds.get(&idle_snd_id).is_some_and(|s| s.released && !s.in_sector));
        assert_eq!(world.particles_destroyed, vec![77, 88]);
        assert_eq!(plane.actor.act_flags, 0);
        assert_eq!(world.indicator_flags & INDF_REFULLING, 0);
        assert_eq!(world.erased_colls.len(), 3);
    }

    #[test]
    fn airplane_ai_flight_standing_and_vrtule() {
        let (mut world, mut plane) = build_airplane_world();
        world.web_nodes = vec![
            MockWebNode {
                id: 100,
                pos: Vec3::new(0.0, 0.0, 0.0),
                conns: vec![WebConn { node: 1, flags: 0 }],
            },
            MockWebNode {
                id: 101,
                pos: Vec3::new(0.0, 0.0, 20.0),
                conns: vec![WebConn { node: 2, flags: 0 }],
            },
            MockWebNode {
                id: 102,
                pos: Vec3::new(20.0, 0.0, 20.0),
                conns: vec![],
            },
        ];

        plane.game_init(&mut world);
        plane.start_node_id = 100;
        plane.node = Some(0);
        plane.prev_node = None;
        plane.actor.pos = Vec3::new(0.0, 0.0, 0.1);
        plane.state = AIRPLANE_STATE_FLYING;
        plane.speed = 24.5;
        plane.play_sound(AIRPLANE_SOUND_TAKEOFF, &mut world);
        let takeoff_snd = plane.sounds[1].unwrap_or(0);

        // Configure a dynamic human hit in the nose sphere sweep to exercise AI_fly push-aside.
        world.add_frame(
            99,
            MockFrame {
                pos: Vec3::new(1.0, 0.0, 5.0),
                ..MockFrame::default()
            },
        );
        world.sphere_hit = Some(SphereSweepHit {
            flags: DYNCOLL_DYNAMIC,
            owner: Some(808),
            owner_type: ACTOR_HUMAN,
            owner_frame: Some(99),
            hit_pos: Vec3::new(1.0, 0.0, 5.0),
            hit_normal: Vec3::UNIT_X,
        });

        // Close enough to node 0 (< 0.5 sq) -> advances to node 1, accelerates past max_speed -> flight sound.
        plane.ai(200, &mut world);
        assert_eq!(plane.prev_node, Some(0));
        assert_eq!(plane.node, Some(1));
        assert!(plane.speed >= plane.max_speed);
        assert_eq!(plane.sound_new, AIRPLANE_SOUND_FLIGHT);
        assert!(!plane.show_vrt);
        assert!(plane.show_on_vrt);
        assert_eq!(world.collision_events.len(), 1);
        assert_eq!(world.collision_events[0].0, 808);
        assert!(approx_eq(world.collision_events[0].1.force, 4000.0));
        if let Some(s) = world.sounds.get(&takeoff_snd) {
            assert!(s.frequency > 0.0);
        }
        let flight_snd = plane.sounds[2].unwrap_or(0);
        if let Some(s) = world.sounds.get(&flight_snd) {
            assert!(s.velocity.magnitude2() > 0.0);
        }

        // Standing/taxi branch stops once prev_node reaches start_node_id + 1.
        world.sphere_hit = None;
        plane.state = AIRPLANE_STATE_STANDING;
        plane.speed = 5.0;
        plane.actor.pos = Vec3::new(0.0, 0.0, 19.9);
        plane.ai(100, &mut world);
        assert_eq!(plane.state, AIRPLANE_STATE_NONE);
        assert!(approx_eq(plane.speed, 0.0));
    }

    #[test]
    fn airplane_update_syncs_colls_and_hits_nearby_actors() {
        let (mut world, mut plane) = build_airplane_world();
        plane.game_init(&mut world);
        plane.state = AIRPLANE_STATE_FLYING;
        plane.actor.pos = Vec3::new(0.0, 0.0, 0.0);
        plane.rot = Quat::IDENTITY;

        // Place a human directly inside the left engine hazard sphere (-2.9, 0.0, 4.0; chest at y+1.5).
        world.active_actors = vec![
            ActiveActorInfo {
                id: 700,
                actor_type: ACTOR_HUMAN,
                pos: Vec3::new(-2.9, -1.5, 4.0),
            },
            ActiveActorInfo {
                id: 701,
                actor_type: ACTOR_CAR, // Cars are ignored by engine proximity kill
                pos: Vec3::new(-2.9, -1.5, 4.0),
            },
            ActiveActorInfo {
                id: 702,
                actor_type: ACTOR_PLAYER, // Out of range
                pos: Vec3::new(50.0, 0.0, 50.0),
            },
        ];

        plane.update(16, &mut world);
        assert_eq!(world.hit_events.len(), 1);
        assert_eq!(world.hit_events[0].0, 700);
        assert_eq!(world.hit_events[0].1.hit_type, HIT_AIRPLANE);
        assert!(approx_eq(world.hit_events[0].1.force, 100.0));

        // Cutscene-played flag suppresses Update entirely.
        world.hit_events.clear();
        plane.actor.act_flags = ACTF_CUTSCENE_PLAY;
        plane.update(16, &mut world);
        assert!(world.hit_events.is_empty());
    }

    #[test]
    fn airplane_hit_damages_nearest_engine_and_spawns_smoke() {
        let (mut world, mut plane) = build_airplane_world();
        plane.game_init(&mut world);
        plane.actor.pos = Vec3::ZERO;
        plane.rot = Quat::IDENTITY;
        world.frame_set_rot(1, Quat::IDENTITY);

        // Hit near left engine (-2.9, 0.0, 4.0) for 250 damage -> drops below 50% (400 -> 150) -> damaged smoke.
        let hit_left = HitEvent {
            hit_type: HIT_SHOT,
            dir: Vec3::UNIT_X,
            pos: Vec3::new(-2.8, 0.0, 4.0),
            normal: Vec3::UNIT_Y,
            force: 250.0,
            attacker: Some(2),
            part: 0,
            frame: Some(1),
        };
        assert!(plane.hit(&hit_left, &mut world));
        assert!(approx_eq(plane.engine_energy_left, 150.0));
        assert!(approx_eq(plane.engine_energy_right, 400.0));
        assert_eq!(plane.smoke_state_left, AIRPLANE_SMOKE_DAMAGED);
        assert_eq!(world.flashes.len(), 1);
        assert_eq!(world.particles_created.len(), 1);
        assert_eq!(world.particles_created[0].1.particle_id, AIRPLANE_PARTICLE_DAMAGED);

        // Hit right engine for 500 damage -> clamped to 0.0 -> destroyed smoke.
        let hit_right = HitEvent {
            pos: Vec3::new(3.0, 0.0, 4.0),
            force: 500.0,
            ..hit_left
        };
        assert!(plane.hit(&hit_right, &mut world));
        assert!(approx_eq(plane.engine_energy_right, 0.0));
        assert_eq!(plane.smoke_state_right, AIRPLANE_SMOKE_DESTROYED);
        assert_eq!(world.particles_created.len(), 2);
        assert_eq!(
            world.particles_created[1].1.particle_id,
            AIRPLANE_PARTICLE_DESTROYED
        );
    }

    #[test]
    fn airplane_savegame_save_and_load_roundtrip() {
        let (mut world, mut plane) = build_airplane_world();
        world.web_nodes = vec![
            MockWebNode {
                id: 1,
                pos: Vec3::ZERO,
                conns: vec![],
            },
            MockWebNode {
                id: 2,
                pos: Vec3::new(0.0, 0.0, 10.0),
                conns: vec![],
            },
        ];
        plane.game_init(&mut world);
        plane.state = AIRPLANE_STATE_FLYING;
        plane.actor.pos = Vec3::new(1.0, 2.0, 3.0);
        plane.speed = 18.5;
        plane.turn_progress = 0.4;
        plane.rot = Quat::make_axis_angle(Vec3::UNIT_Y, 0.5);
        plane.rot_init = Quat::make_axis_angle(Vec3::UNIT_X, 0.2);
        plane.node = Some(1);
        plane.prev_node = Some(0);
        plane.propeller_angle = 1.25;
        plane.propeller_turn = 0.08;
        plane.show_on_vrt = true;
        plane.show_vrt = false;
        plane.engine_energy_left = 100.0;
        plane.engine_energy_right = 0.0;
        plane.sound_new = AIRPLANE_SOUND_FLIGHT;

        assert_eq!(plane.save_game_get_size(), ACTOR_SAVEGAME_SIZE + AIRPLANE_SAVEGAME_SIZE);
        let mut buf = vec![0u8; plane.save_game_get_size()];
        let mut save_cursor = 0usize;
        assert!(plane.save_game_save(&mut buf, &mut save_cursor, &world));
        // Matches VC6 quirk: cursor advanced past actor header only.
        assert_eq!(save_cursor, ACTOR_SAVEGAME_SIZE);

        let mut loaded = Airplane::new(50);
        loaded.actor.frame = Some(1);
        loaded.game_init(&mut world);
        let mut load_cursor = 0usize;
        assert!(loaded.save_game_load(&buf, &mut load_cursor, &mut world));
        assert_eq!(load_cursor, ACTOR_SAVEGAME_SIZE);
        assert_eq!(loaded.state, AIRPLANE_STATE_FLYING);
        assert!(approx_eq(loaded.speed, 18.5));
        assert!(approx_eq(loaded.turn_progress, 0.4));
        assert_eq!(loaded.node, Some(1));
        assert_eq!(loaded.prev_node, Some(0));
        assert!(loaded.show_on_vrt);
        assert!(!loaded.show_vrt);
        assert!(approx_eq(loaded.engine_energy_left, 100.0));
        assert!(approx_eq(loaded.engine_energy_right, 0.0));
        assert_eq!(loaded.sound_new, AIRPLANE_SOUND_FLIGHT);
        assert_eq!(loaded.smoke_state_left, AIRPLANE_SMOKE_DAMAGED);
        assert_eq!(loaded.smoke_state_right, AIRPLANE_SMOKE_DESTROYED);

        // Wrong airplane save version fails cleanly.
        buf[ACTOR_SAVEGAME_SIZE] = 99;
        let mut bad_cursor = 0usize;
        assert!(!loaded.save_game_load(&buf, &mut bad_cursor, &mut world));
    }

    // ------------------------------------------------------------------------
    // PhThing SaveGame tests (3 missing functions)
    // ------------------------------------------------------------------------

    #[test]
    fn phthing_savegame_get_size_save_and_load_roundtrip() {
        let mut world = MockWorld::new();
        world.add_frame(
            10,
            MockFrame {
                pos: Vec3::new(3.0, 4.0, 5.0),
                rot: Quat::make_axis_angle(Vec3::UNIT_Y, 0.7),
                ..MockFrame::default()
            },
        );
        let mut src = PhThing::new(80, ACTOR_PUBLIC_PHYSICS);
        assert!(src.init(10, &mut world));
        src.game_init(&mut world);
        src.has_center_offset = true;
        src.center_offset = Vec3::new(0.1, 0.2, 0.3);
        src.thing_type = PHTHING_BOX;
        src.max_step = 0.02;
        src.weight = 15.0;
        src.inv_inertia = Vec3::new(0.2, 0.3, 0.4);
        src.velocity = Vec3::new(1.0, 2.0, 3.0);
        src.rot_velocity = Vec3::new(0.1, 0.2, 0.3);
        src.friction = 0.55;
        src.bounce = 1.02;
        src.contact_reach = 0.05;
        src.stiffness = 2000.0;
        src.unknown_258 = 60.0;
        src.width = 0.4;
        src.radius = 0.5;
        src.rolling_friction = 0.01;
        src.spring_force = 12.5;
        src.contact_pos = Vec3::new(3.0, 3.5, 5.0);
        src.rest_time = 0.25;

        assert_eq!(src.save_game_get_size(), ACTOR_SAVEGAME_SIZE + PHTHING_SAVEGAME_SIZE);
        let mut buf = vec![0u8; src.save_game_get_size()];
        let mut cursor = 0usize;
        assert!(src.save_game_save(&mut buf, &mut cursor, &world));
        assert_eq!(cursor, 224);

        let mut dst = PhThing::new(80, ACTOR_PUBLIC_PHYSICS);
        dst.actor.frame = Some(10);
        dst.has_center_offset = true;
        let mut load_cursor = 0usize;
        assert!(dst.save_game_load(&buf, &mut load_cursor, &mut world));
        assert_eq!(load_cursor, 224);
        assert_eq!(dst.thing_type, PHTHING_BOX);
        assert!(approx_eq(dst.weight, 15.0));
        assert!(approx_eq(dst.velocity.x, 1.0));
        assert!(approx_eq(dst.contact_reach, 0.05));
        assert!(approx_eq(dst.contact_dist, 0.05));
        assert!(approx_eq(dst.rest_time, 0.25));
        assert!(approx_eq(dst.gravity_force.y, -150.0));
        assert!(!world.updated_colls.is_empty());

        // Invalid PhThing version returns false.
        buf[ACTOR_SAVEGAME_SIZE] = 0;
        let mut bad_cursor = 0usize;
        assert!(!dst.save_game_load(&buf, &mut bad_cursor, &mut world));
    }

    // ------------------------------------------------------------------------
    // CrashObj tests (all 8 missing functions)
    // ------------------------------------------------------------------------

    #[test]
    fn crash_obj_ai_destroy_and_health_effects() {
        let mut world = MockWorld::new();
        world.add_frame(
            20,
            MockFrame {
                pos: Vec3::new(5.0, 1.0, -3.0),
                dir: Vec3::UNIT_Z,
                ..MockFrame::default()
            },
        );

        // 1) CRASHF_DESTROY fast path
        let mut obj_destroy = CrashObj::new(201);
        obj_destroy.ph.actor.frame = Some(20);
        obj_destroy.flags = CRASHF_DESTROY;
        obj_destroy.ai(16, &mut world);
        assert_eq!(world.invalidated_actors, vec![(201, false)]);
        assert_eq!(world.removed_temp_actors, vec![201]);

        // 2) Health depleted triggers all configured effects
        let mut obj = CrashObj::new(202);
        obj.ph.actor.frame = Some(20);
        obj.flags = CRASHF_HEALTH
            | CRASHF_FIRE
            | CRASHF_EXPLODE
            | CRASHF_GLASS
            | CRASHF_SPARKS
            | CRASHF_DEBRIS
            | CRASHF_MODEL
            | CRASHF_PARTICLE;
        obj.health = -1.0;
        obj.model_name = Some("lamp_c".to_string());
        obj.crash_number = 1;
        obj.particle = 7;
        obj.power = 42.0;
        obj.ai(16, &mut world);

        assert_eq!(world.fires.len(), 1);
        assert_eq!(world.fires[0].duration_ms, 5000);
        assert_eq!(world.explosions.len(), 1);
        assert_eq!(world.explosions[0].sound_id, SOUND_EXPLOSION);
        assert_eq!(world.glass_breaks, vec![(20, "lustr1.wav".to_string())]);
        assert_eq!(world.flashes.len(), 1);
        assert_eq!(world.debris.len(), 1);
        assert_eq!(world.crash_requests.len(), 1);
        assert_eq!(world.crash_requests[0].model_name, "lamp_c2.i3d");
        assert_eq!(obj.crash_number, 2);
        assert_eq!(world.particles_created.len(), 1);
        assert_eq!(world.particles_created[0].1.particle_id, 7);
        assert_eq!(world.removed_temp_actors.last(), Some(&202));

        // 3) Healthy object falls through to C_PhThing::AI
        let mut healthy = CrashObj::new(203);
        healthy.ph.actor.frame = Some(20);
        healthy.flags = CRASHF_HEALTH;
        healthy.health = 50.0;
        healthy.ph.velocity = Vec3::new(10.0, 0.0, 0.0);
        healthy.ph.gravity_force = Vec3::ZERO;
        healthy.ai(50, &mut world);
        assert!(healthy.ph.actor.pos.x > 0.0);
    }

    #[test]
    fn crash_obj_game_init_collision_hit_savegame_and_material() {
        let mut world = MockWorld::new();
        world.add_frame(30, MockFrame::default());

        let mut count = 0i32;
        let mut obj = CrashObj::new(301);
        obj.ph.actor.frame = Some(30);
        obj.material_id = 19;
        obj.flags = CRASHF_HEALTH;
        obj.health = 10.0;
        obj.game_init(&mut count, &mut world);
        assert_eq!(count, 1);
        assert_eq!(obj.get_material_id(Some(30)), 19);

        // SaveGame methods delegate to C_actor (13 bytes).
        assert_eq!(obj.save_game_get_size(), ACTOR_SAVEGAME_SIZE);
        let mut buf = vec![0u8; obj.save_game_get_size()];
        let mut cursor = 0usize;
        assert!(obj.save_game_save(&mut buf, &mut cursor, &world));
        assert_eq!(cursor, ACTOR_SAVEGAME_SIZE);

        let mut loaded = CrashObj::new(301);
        loaded.ph.actor.frame = Some(30);
        let mut lcursor = 0usize;
        assert!(loaded.save_game_load(&buf, &mut lcursor, &mut world));
        assert_eq!(lcursor, ACTOR_SAVEGAME_SIZE);

        // Collision with has_physics = false
        obj.has_physics = false;
        obj.ph.actor.act_state = ACTSTATE_INACTIVE;
        let coll_ev = CollisionEvent {
            other: Some(2),
            point: Vec3::ZERO,
            vel: Vec3::new(3.0, 4.0, 0.0), // magnitude 5.0
            normal: Vec3::UNIT_Y,
            force: 5.0,
            frame: Some(30),
        };
        assert!(!obj.collision(&coll_ev, &mut world));
        assert!(approx_eq(obj.health, 5.0));
        assert!(approx_eq(obj.power, 5.0));
        assert_eq!(obj.crash_dir, Vec3::new(3.0, 4.0, 0.0));
        assert_eq!(obj.crash_pos, Vec3::new(-3.0, -4.0, 0.0));
        assert_eq!(obj.ph.actor.act_state, ACTSTATE_INACTIVE);

        // Hit with has_physics = false drops health below 0 -> wakes to ACTSTATE_ACTIVE.
        let hit_ev = HitEvent {
            hit_type: HIT_SHOT,
            dir: Vec3::UNIT_Z,
            pos: Vec3::new(1.0, 2.0, 3.0),
            normal: Vec3::UNIT_Y,
            force: 8.0,
            attacker: Some(2),
            part: 0,
            frame: Some(30),
        };
        assert!(obj.hit(&hit_ev, &mut world));
        assert!(approx_eq(obj.health, -3.0));
        assert_eq!(obj.crash_pos, Vec3::new(1.0, 2.0, 2.0));
        assert_eq!(obj.ph.actor.act_state, ACTSTATE_ACTIVE);
        assert!(world.act_state_changes > 0);

        // With has_physics = true, Collision and Hit forward to C_PhThing.
        obj.has_physics = true;
        assert!(obj.collision(&coll_ev, &mut world));
        assert!(obj.hit(&hit_ev, &mut world));
        assert!(obj.ph.velocity.magnitude2() > 0.0);
    }

    // ------------------------------------------------------------------------
    // PublicPhysics tests (all 6 missing functions)
    // ------------------------------------------------------------------------

    #[test]
    fn public_physics_lifecycle_cap_ai_update_collision_and_hit() {
        let mut world = MockWorld::new();
        let mut spawned: Vec<ActorId> = Vec::new();

        // Spawn 31 public physics objects -> oldest (1000) is evicted when exceeding MAX_SPAWNED_THINGS (30).
        for idx in 0..=MAX_SPAWNED_THINGS {
            let actor_id = 1000 + idx as ActorId;
            let frame_id = 2000 + idx as FrameId;
            world.add_frame(frame_id, MockFrame::default());
            let mut pp = PublicPhysics::new(actor_id);
            assert!(pp.init(frame_id, &mut world));
            pp.game_init(&mut spawned, &mut world);
            assert!(pp.ph.actor.not_saved);
            assert_eq!(world.frames.get(&frame_id).map(|f| f.ref_count), Some(2));
        }

        assert_eq!(spawned.len(), MAX_SPAWNED_THINGS);
        assert_eq!(spawned.first(), Some(&1001));
        assert_eq!(world.invalidated_actors, vec![(1000, false)]);
        assert_eq!(world.removed_temp_actors, vec![1000]);

        // Exercise AI, Update, Collision, and Hit forwarding.
        world.add_frame(3000, MockFrame::default());
        let mut pp = PublicPhysics::new(3000);
        assert!(pp.init(3000, &mut world));
        pp.game_init(&mut spawned, &mut world);

        let coll = CollisionEvent {
            other: Some(2),
            point: Vec3::new(0.0, 0.5, 0.0),
            vel: Vec3::new(4.0, 0.0, 0.0),
            normal: Vec3::UNIT_X,
            force: 4.0,
            frame: Some(3000),
        };
        assert!(pp.collision(&coll, &mut world));
        assert!(pp.ph.velocity.x > 0.0);

        let hit = HitEvent {
            hit_type: HIT_STROKE,
            dir: Vec3::UNIT_Z,
            pos: Vec3::ZERO,
            normal: Vec3::UNIT_Y,
            force: 5.0,
            attacker: Some(2),
            part: 0,
            frame: Some(3000),
        };
        assert!(pp.hit(&hit, &mut world));
        assert!(pp.ph.velocity.z > 0.0);

        let prev_pos = pp.ph.actor.pos;
        pp.ai(50, &mut world);
        assert!(pp.ph.actor.pos.x > prev_pos.x);

        let prev_updates = world.frames.get(&3000).map(|f| f.updates).unwrap_or(0);
        pp.update(50, &mut world);
        assert!(world.frames.get(&3000).map(|f| f.updates).unwrap_or(0) > prev_updates);
        if let Some(snd_id) = pp.ph.sound {
            if let Some(s) = world.sounds.get(&snd_id) {
                assert!(approx_eq(s.pos.x, 0.0));
            }
        }
    }
}
