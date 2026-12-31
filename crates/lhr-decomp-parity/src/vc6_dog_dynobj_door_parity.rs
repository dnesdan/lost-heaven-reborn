#![forbid(unsafe_code)]
//! Day 3 VC6 Parity Port — Dog, DynObject & Door Actors (`Game.exe`).
//!
//! Faithful pure-std behavioral ports of all 37 missing VC6-matched functions across:
//! - `game/actors/C_dog.cpp` (14 functions):
//!   - `C_dog::SaveData` (`0x004342d0`, RVA `0x342d0`) -> [`DogActor::save_data`]
//!   - `C_dog::LoadData` (`0x00434410`, RVA `0x34410`) -> [`DogActor::load_data`]
//!   - `C_dog::DuplicateFrom` (`0x00434630`, RVA `0x34630`) -> [`DogActor::duplicate_from`]
//!   - `C_dog::GameInit` (`0x00434690`, RVA `0x34690`) -> [`DogActor::game_init`]
//!   - `C_dog::GameDone` (`0x00434b70`, RVA `0x34b70`) -> [`DogActor::game_done`]
//!   - `C_dog::Hit` (`0x004352a0`, RVA `0x352a0`) -> [`DogActor::hit`]
//!   - `C_dog::AI` (`0x004356e0`, RVA `0x356e0`) -> [`DogActor::ai`]
//!   - `C_dog::Update` (`0x00437070`, RVA `0x37070`) -> [`DogActor::update`]
//!   - `dog_notify_callback` (`0x00437dd0`, RVA `0x37dd0`) -> [`dog_notify_callback`]
//!   - `C_dog::SaveGameGetSize` (`0x00438960`, RVA `0x38960`) -> [`DogActor::save_game_get_size`]
//!   - `C_dog::SaveGameSave` (`0x00438970`, RVA `0x38970`) -> [`DogActor::save_game_save`]
//!   - `C_dog::SaveGameLoad` (`0x00438b50`, RVA `0x38b50`) -> [`DogActor::save_game_load`]
//!   - `C_dog::Collision` (`0x00438e20`, RVA `0x38e20`) -> [`DogActor::collision`]
//!   - `C_dog::cbCollTester` (`0x00438eb0`, RVA `0x38eb0`) -> [`DogActor::cb_coll_tester`]
//! - `game/actors/C_dyn_object.cpp` (13 functions):
//!   - `C_dyn_object::Collision` (`0x00414aa0`, RVA `0x14aa0`) -> [`DynObjectActor::collision`]
//!   - `C_dyn_object::Hit` (`0x00414e00`, RVA `0x14e00`) -> [`DynObjectActor::hit`]
//!   - `C_dyn_object::Init` (`0x004189d0`, RVA `0x189d0`) -> [`DynObjectActor::init`]
//!   - `C_dyn_object::cbEnumColl` (`0x00418e60`, RVA `0x18e60`) -> [`DynObjectActor::cb_enum_coll`]
//!   - `C_dyn_object::GameInit` (`0x004195f0`, RVA `0x195f0`) -> [`DynObjectActor::game_init`]
//!   - `C_dyn_object::SaveData` (`0x00419b20`, RVA `0x19b20`) -> [`DynObjectActor::save_data`]
//!   - `C_dyn_object::LoadData` (`0x00419b80`, RVA `0x19b80`) -> [`DynObjectActor::load_data`]
//!   - `C_dyn_object::AI` (`0x00419c70`, RVA `0x19c70`) -> [`DynObjectActor::ai`]
//!   - `C_dyn_object::AddToCutscene` (`0x0041b6b0`, RVA `0x1b6b0`) -> [`DynObjectActor::add_to_cutscene`]
//!   - `C_dyn_object::RecordKey` (`0x0041b6d0`, RVA `0x1b6d0`) -> [`DynObjectActor::record_key`]
//!   - `C_dyn_object::GetRecordPos` (`0x0041bae0`, RVA `0x1bae0`) -> [`DynObjectActor::get_record_pos`]
//!   - `C_dyn_object::GetRecordRot` (`0x0041bb00`, RVA `0x1bb00`) -> [`DynObjectActor::get_record_rot`]
//!   - `C_dyn_object::PlayStep` (`0x00443ff0`, RVA `0x43ff0`) -> [`DynObjectActor::play_step`]
//! - `game/actors/C_door.cpp` (10 functions):
//!   - `C_door::DuplicateFrom` (`0x004393c0`, RVA `0x393c0`) -> [`DoorActor::duplicate_from`]
//!   - `C_door::Hit` (`0x00439480`, RVA `0x39480`) -> [`DoorActor::hit`]
//!   - `C_door::AI` (`0x004399c0`, RVA `0x399c0`) -> [`DoorActor::ai`]
//!   - `C_door::NetDirect` (`0x00439e90`, RVA `0x39e90`) -> [`DoorActor::net_direct`]
//!   - `C_door::SaveData` (`0x0043ae50`, RVA `0x3ae50`) -> [`DoorActor::save_data`]
//!   - `C_door::LoadData` (`0x0043b030`, RVA `0x3b030`) -> [`DoorActor::load_data`]
//!   - `C_door::SaveGameGetSize` (`0x0043b4f0`, RVA `0x3b4f0`) -> [`DoorActor::save_game_get_size`]
//!   - `C_door::SaveGameSave` (`0x0043b500`, RVA `0x3b500`) -> [`DoorActor::save_game_save`]
//!   - `C_door::SaveGameLoad` (`0x0043b560`, RVA `0x3b560`) -> [`DoorActor::save_game_load`]
//!   - `C_door::ChangeState` (`0x0043bcc0`, RVA `0x3bcc0`) -> [`DoorActor::change_state`]

use std::collections::BTreeMap;
use std::f32::consts::{FRAC_PI_2, FRAC_PI_4, PI};
use std::ops::{Add, AddAssign, Div, DivAssign, Mul, MulAssign, Neg, Sub, SubAssign};

// ============================================================================
// Constants (exact Game.exe / LS3DF / mafia-re VC6 values)
// ============================================================================

/// Zero-epsilon matching LS3DF `MRG_ZERO` (`ls3df.h`).
pub const MRG_ZERO: f32 = 1.0e-8;

/// Quaternion SLERP linear-fallback threshold (`DELTA`, `I3d_math.cpp:20`).
pub const QUAT_SLERP_DELTA: f32 = 0.0001;

/// Gravity constant (`C_dyn_object.cpp:23`, `0x63d698`).
pub const DYN_GRAVITY: Vec3 = Vec3 {
    x: 0.0,
    y: -9.81,
    z: 0.0,
};

// Actor type identifiers (`C_actor.h:16-55`)
pub const ACTOR_ACTOR: i32 = 1;
pub const ACTOR_PLAYER: i32 = 2;
pub const ACTOR_HUMAN: i32 = 3;
pub const ACTOR_CAR: i32 = 4;
pub const ACTOR_DOOR: i32 = 6;
pub const ACTOR_RAILWAY: i32 = 8;
pub const ACTOR_DYN_OBJECT: i32 = 9;
pub const ACTOR_DOG: i32 = 0x15;
pub const ACTOR_ENTITY: i32 = 0x1b;
pub const ACTOR_DROP_IN_WEAPON: i32 = 0x25;

// Actor states (`C_actor.h:65-67`)
pub const ACTSTATE_ACTIVE: i32 = 0;
pub const ACTSTATE_INACTIVE: i32 = 1;
pub const ACTSTATE_NONE: i32 = 2;

// Actor cutscene flags (`C_actor.h:89-96`)
pub const ACTF_CUTSCENE_PLAYED: i32 = 0x1;
pub const ACTF_CUTSCENE_RECORDED: i32 = 0x2;

// Hit types (`C_actor.h:75-84`)
pub const HIT_SHOT: i32 = 0;
pub const HIT_STROKE: i32 = 1;
pub const HIT_EXPLOSION: i32 = 2;
pub const HIT_FIRE: i32 = 3;
pub const HIT_DOG_BITE: i32 = 4;

// Frame & visual constants (`I3d_common.h`, `I3d_visual.h`)
pub const FRAME_NULL: u32 = 0;
pub const FRAME_VISUAL: u32 = 1;
pub const FRAME_SOUND: u32 = 4;
pub const FRAME_SECTOR: u32 = 5;
pub const FRAME_DUMMY: u32 = 6;
pub const FRAME_TARGET: u32 = 7;
pub const FRAME_MODEL: u32 = 9;

pub const VISF_PROJECTOR: u32 = 0x2000;
pub const ENUMF_DUMMY: u32 = 0x20;
pub const ENUMF_TARGET: u32 = 0x40;
pub const ENUMF_ALL: u32 = 0xffff;
pub const CBM_ANIMNOTE: u32 = 0x200;
pub const I3DENUMRET_OK: u32 = 0;
pub const I3DANIMOP_NONE: u32 = 0;
pub const I3DANIMOP_ONCE: u32 = 1;

// Mission options (`common/settings.h`)
pub const OPTION_LOW: i32 = 0;
pub const OPTION_MEDIUM: i32 = 1;
pub const OPTION_HIGH: i32 = 2;

// Collision constants (`g_colls.h`, `C_dyn_object.h`)
pub const COLF_ALL: u32 = 0xffff_ffff;
pub const DYNCOLL_OBB: u32 = 0x40;
pub const DYNCOLL_SPHERE: u32 = 0x42;
pub const DYNCOLL_DYNA: u32 = 0x81;
pub const DYNCOLL_DYNS: u32 = 0x82;
pub const DYNCOLLF_LOWER: u32 = 0x1;
pub const DYNCOLLF_UPPER: u32 = 0x2;
pub const DYNCOLLF_PHTHING: u32 = 0x800;
pub const DYNCOLLF_BOX: u32 = 0x1000;
pub const DYNCOLLF_DOG_PUMPER: u32 = 0x0010_0000;
pub const DYNCOLLF_TRACK: u32 = 0x0020_0000;
pub const COLLHF_DYNAMIC: u32 = 0x40;

// Path web & AI path constants (`pathweb.h`, `jp_ai_main.h`)
pub const WEB_NONE: u16 = 0xffff;
pub const WEB_NODES_ANY: u16 = 0xffff;
pub const WEBF_PEDESTRIAN: u16 = 0x1;
pub const WEBF_WALK_AREA: u16 = 0x2;
pub const WEBF_ONEWAY: u16 = 0x80;

pub const AIPATH_END: i32 = 0;
pub const AIPATH_NORMAL: i32 = 1;
pub const AIPATH_SPECIAL: i32 = 2;
pub const AIPATH_BLOCKED: i32 = 3;
pub const AIPATH_FAILED: i32 = 4;

pub const UPDATESPEC_WAIT: i32 = 0;
pub const UPDATESPEC_NORMAL: i32 = 1;
pub const UPDATESPEC_SPECIAL: i32 = 2;
pub const UPDATESPEC_END: i32 = 3;

// Actor savegame header (`C_actor.h:150-163`)
pub const ACTOR_SAVEGAME_VERSION: u8 = 3;
pub const ACTOR_SAVEGAME_SIZE: usize = 0x0d;

// Dog constants (`C_dog.h`, `C_dog.cpp`, `g_material.h`, `game.h`)
pub const DOGANIM_BREATH: u32 = 0;
pub const DOGANIM_WALK: u32 = 1;
pub const DOGANIM_RUN: u32 = 2;
pub const DOGANIM_SIT: u32 = 3;
pub const DOGANIM_STAND: u32 = 4;
pub const DOGANIM_HIT: u32 = 5;
pub const DOGANIM_DEATH: u32 = 6;
pub const DOGANIM_SITTING: u32 = 7;
pub const DOGANIM_BARK1: u32 = 8;
pub const DOGANIM_TURN_L: u32 = 9;
pub const DOGANIM_TURN_R: u32 = 10;
pub const DOGANIM_ATTACK: u32 = 11;
pub const DOGANIM_DRB: u32 = 12;

pub const DOG_DATA_VERSION: u8 = 1;
pub const DOG_SAVEGAME_VERSION: u8 = 6;
pub const DOG_SAVEGAME_SIZE: usize = 0x64;
pub const DOG_NUM_SOUNDS: usize = 5;
pub const DOG_NOTE_STEP_1: u32 = 1;
pub const DOG_NOTE_STEP_2: u32 = 2;
pub const DOG_NOTE_STEP_4: u32 = 4;
pub const DOG_NOTE_STEP_5: u32 = 5;
pub const DOG_NOTE_BARK: u32 = 90;
pub const GAMEITEM_SPECIAL_ACTION: u16 = 1;
pub const GAMEITEM_DOG_HEAD: u16 = 32;
pub const TRACK_TEXTURE_PAW: i32 = 8;

// DynObject constants (`C_dyn_object.h`, `C_dyn_object.cpp`)
pub const DYN_NUM_PARTS: usize = 3;
pub const DYN_NUM_RING: usize = 30;
pub const DYN_NUM_CORNERS: usize = 8;
pub const DYN_MAX_HITS: usize = 50;
pub const DYN_MAX_TOUCHING: usize = 5;
pub const DYN_MAX_SLIDE: usize = 29;
pub const DYN_MAX_HIT_LIST: usize = 40;
pub const DYN_OBJECT_DATA_VERSION: i32 = 0x11;
pub const DYN_OBJECT_RECORD_SIZE: usize = 0x28;
pub const DYN_OBJECT_RECORD_TYPE2_SIZE: usize = 0x30;
pub const RECORDS_NO_KEY: i32 = -666;

// Door constants (`C_door.h`, `tools.h`)
pub const DOORF_IN_GAMEINIT: u32 = 0x1;
pub const DOORF_NO_COLL: u32 = 0x2;
pub const DOORF_NO_USE: u32 = 0x4;
pub const DOORF_SILENT: u32 = 0x8;
pub const DOORF_REVERSE: u32 = 0x10;
pub const DOORF_LOCKED: u32 = 0x20;
pub const DOORF_USING: u32 = 0x40;

pub const DOOR_DATA_VERSION: i32 = 8;
pub const DOOR_SAVEGAME_VERSION: u8 = 1;
pub const DOOR_SAVEGAME_SIZE: usize = 0x0c;

pub const USING_ACTION_OPEN_DOOR: i32 = 2000;
pub const USING_ACTION_CLOSE_DOOR: i32 = 2001;
pub const USING_ACTION_USE_SWITCH: i32 = 2002;

// ============================================================================
// Pure-std Math Primitives (exact LS3DF row-vector conventions)
// ============================================================================

/// 2D vector matching `S_vector2`.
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
    pub const ONE: Self = Self {
        x: 1.0,
        y: 1.0,
        z: 1.0,
    };

    pub const fn new(x: f32, y: f32, z: f32) -> Self {
        Self { x, y, z }
    }

    pub fn dot(self, rhs: Self) -> f32 {
        self.x * rhs.x + self.y * rhs.y + self.z * rhs.z
    }

    pub fn cross(self, rhs: Self) -> Self {
        Self {
            x: self.y * rhs.z - self.z * rhs.y,
            y: self.z * rhs.x - self.x * rhs.z,
            z: self.x * rhs.y - self.y * rhs.x,
        }
    }

    pub fn magnitude_sq(self) -> f32 {
        self.dot(self)
    }

    pub fn magnitude(self) -> f32 {
        let sq = self.magnitude_sq();
        if sq < MRG_ZERO {
            return 0.0;
        }
        if (sq - 1.0).abs() < MRG_ZERO {
            return 1.0;
        }
        sq.sqrt()
    }

    /// LS3DF `S_vector::Normalize` (with exact degenerate unit fallback).
    pub fn normalize(&mut self) {
        let sq = self.magnitude_sq();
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

    /// LS3DF `S_vector::AngleTo` (`I3d_math.cpp:919`).
    pub fn angle_to(self, rhs: Self) -> f32 {
        let f = self.magnitude() * rhs.magnitude();
        if f < MRG_ZERO {
            return 0.0;
        }
        let acos_val = (self.dot(rhs) / f).clamp(-1.0, 1.0);
        acos_val.acos()
    }

    /// Component-wise product (`S_vector::operator*(const S_vector&)`).
    pub fn mul_comp(self, rhs: Self) -> Self {
        Self {
            x: self.x * rhs.x,
            y: self.y * rhs.y,
            z: self.z * rhs.z,
        }
    }

    /// Row-vector transform by affine 4x4 matrix (`S_vector::operator*(const S_matrix&)`).
    pub fn transform_point(self, m: &Mat4) -> Self {
        Self {
            x: self.x * m.m[0][0] + self.y * m.m[1][0] + self.z * m.m[2][0] + m.m[3][0],
            y: self.x * m.m[0][1] + self.y * m.m[1][1] + self.z * m.m[2][1] + m.m[3][1],
            z: self.x * m.m[0][2] + self.y * m.m[1][2] + self.z * m.m[2][2] + m.m[3][2],
        }
    }

    /// Row-vector rotation by upper 3x3 (`S_vector::RotateByMatrix`).
    pub fn rotate_by_matrix(self, m: &Mat4) -> Self {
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

impl Div<f32> for Vec3 {
    type Output = Self;
    fn div(self, rhs: f32) -> Self {
        Self::new(self.x / rhs, self.y / rhs, self.z / rhs)
    }
}

impl DivAssign<f32> for Vec3 {
    fn div_assign(&mut self, rhs: f32) {
        self.x /= rhs;
        self.y /= rhs;
        self.z /= rhs;
    }
}

impl Neg for Vec3 {
    type Output = Self;
    fn neg(self) -> Self {
        Self::new(-self.x, -self.y, -self.z)
    }
}

/// Quaternion matching LS3DF `S_quat` (`s`, `v`).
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
    pub const ZERO: Self = Self {
        s: 0.0,
        v: Vec3::ZERO,
    };

    pub const fn new(s: f32, x: f32, y: f32, z: f32) -> Self {
        Self {
            s,
            v: Vec3::new(x, y, z),
        }
    }

    /// LS3DF `S_quat::Make(const S_vector &axis, float angle)` (`I3d_math.cpp:1054`).
    pub fn from_axis_angle(axis: Vec3, angle: f32) -> Self {
        let half = angle * 0.5;
        let mut s = half.cos();
        let mut v = axis * half.sin();
        let sq = v.x * v.x + v.y * v.y + v.z * v.z + s * s;
        if (sq - 1.0).abs() < MRG_ZERO {
            return Self { s, v };
        }
        if sq < MRG_ZERO {
            return Self::IDENTITY;
        }
        let inv = 1.0 / sq.sqrt();
        v *= inv;
        s *= inv;
        Self { s, v }
    }

    /// LS3DF `S_quat::operator*` (`I3d_math.h:1438`).
    pub fn mul_quat(self, q: Self) -> Self {
        let s1 = self.s;
        let s = self.s * q.s - self.v.dot(q.v);
        let v = q.v * s1 + self.v * q.s + self.v.cross(q.v);
        Self { s, v }
    }

    /// LS3DF `S_quat::RotationMatrix` (`I3d_math.cpp:995`).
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

    /// LS3DF `S_quat::Slerp` (`I3d_math.cpp:1221`).
    pub fn slerp(self, q: Self, t: f32) -> Self {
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
            s: scale0 * self.s + scale1 * to1[3],
            v: Vec3::new(
                scale0 * self.v.x + scale1 * to1[0],
                scale0 * self.v.y + scale1 * to1[1],
                scale0 * self.v.z + scale1 * to1[2],
            ),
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

    pub const ZERO: Self = Self { m: [[0.0; 4]; 4] };

    pub fn row(&self, r: usize) -> Vec3 {
        Vec3::new(self.m[r][0], self.m[r][1], self.m[r][2])
    }

    pub fn set_row(&mut self, r: usize, v: Vec3) {
        self.m[r][0] = v.x;
        self.m[r][1] = v.y;
        self.m[r][2] = v.z;
    }

    /// Affine matrix multiplication (`S_matrix::Make`).
    pub fn mul_affine(&self, b: &Self) -> Self {
        let mut r = Self::IDENTITY;
        for i in 0..3 {
            for j in 0..3 {
                r.m[i][j] = self.m[i][0] * b.m[0][j]
                    + self.m[i][1] * b.m[1][j]
                    + self.m[i][2] * b.m[2][j];
            }
            r.m[i][3] = 0.0;
        }
        for j in 0..3 {
            r.m[3][j] = self.m[3][0] * b.m[0][j]
                + self.m[3][1] * b.m[1][j]
                + self.m[3][2] * b.m[2][j]
                + b.m[3][j];
        }
        r.m[3][3] = 1.0;
        r
    }

    /// Affine matrix inverse matching LS3DF `S_matrix::Inverse` (`I3d_math.cpp:255`).
    pub fn inverse(&self) -> (Self, bool) {
        let c00 = self.m[1][1] * self.m[2][2] - self.m[2][1] * self.m[1][2];
        let c10 = self.m[2][2] * self.m[1][0] - self.m[2][0] * self.m[1][2];
        let c20 = self.m[2][1] * self.m[1][0] - self.m[1][1] * self.m[2][0];
        let det = self.m[0][0] * c00 - c10 * self.m[0][1] + c20 * self.m[0][2];
        if det.abs() < MRG_ZERO {
            return (Self::IDENTITY, false);
        }
        let inv_det = 1.0 / det;
        let mut out = Self::IDENTITY;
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
        out.m[3][0] = -(self.m[3][0] * out.m[0][0]
            + self.m[3][1] * out.m[1][0]
            + self.m[3][2] * out.m[2][0]);
        out.m[3][1] = -(self.m[3][0] * out.m[0][1]
            + self.m[3][1] * out.m[1][1]
            + self.m[3][2] * out.m[2][1]);
        out.m[3][2] = -(self.m[3][0] * out.m[0][2]
            + self.m[3][1] * out.m[1][2]
            + self.m[3][2] * out.m[2][2]);
        out.m[3][3] = 1.0;
        (out, true)
    }

    pub fn invert(&mut self) -> bool {
        let (inv, ok) = self.inverse();
        *self = inv;
        ok
    }

    /// LS3DF `S_matrix::SetDir3` (`I3d_math.cpp:740`).
    pub fn set_dir_up(&mut self, dir: Vec3, up: Vec3) {
        let z = dir.normalized();
        let mut u = up - z * up.dot(z);
        if u.magnitude_sq() < MRG_ZERO {
            u = Vec3::UNIT_Z - z * z.z;
            if u.magnitude_sq() < MRG_ZERO {
                u = Vec3::UNIT_Y - z * z.y;
                if u.magnitude_sq() < MRG_ZERO {
                    u = Vec3::UNIT_Y;
                }
            }
        }
        let y = u.normalized();
        let x = u.cross(dir).normalized();
        self.set_row(0, x);
        self.set_row(1, y);
        self.set_row(2, z);
    }
}

/// Plane matching LS3DF `S_plane`.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Plane {
    pub normal: Vec3,
    pub d: f32,
}

/// Axis-aligned bounding box matching `I3D_bbox`.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct BBox {
    pub min: Vec3,
    pub max: Vec3,
}

/// Bounding sphere matching `I3D_bsphere`.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct BSphere {
    pub pos: Vec3,
    pub radius: f32,
}

/// Hierarchy bound volume matching `I3D_bvolume`.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct BVolume {
    pub bbox: BBox,
    pub bsphere: BSphere,
}

/// `AngleTo2` (`C_actor.cpp:1792`): signed angle difference brought into `[-PI, PI]`.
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

/// `RotateDir` (`C_actor.cpp:1807`): rotate about Y, clear Y, and normalize.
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

// ============================================================================
// Common Engine Helpers (S_timer, C_chunk, S_actor_savegame, I3D_frame)
// ============================================================================

/// Timer matching `S_timer` (`tools.h:16-39`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GameTimer {
    pub time: u32,
    pub period: u32,
}

impl Default for GameTimer {
    fn default() -> Self {
        Self {
            time: 0,
            period: 200,
        }
    }
}

impl GameTimer {
    pub const fn new(period: u32) -> Self {
        Self { time: 0, period }
    }

    pub fn reset(&mut self, period: u32) {
        self.time = 0;
        self.period = period;
    }

    pub fn tick(&mut self, dt: u32) -> bool {
        self.time = self.time.saturating_add(dt);
        if self.time <= self.period {
            return false;
        }
        self.time -= self.period;
        true
    }
}

/// Little-endian binary chunk reader/writer matching `C_chunk` for `SaveData`/`LoadData`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ChunkBuffer {
    pub bytes: Vec<u8>,
    pub pos: usize,
}

impl ChunkBuffer {
    pub fn new() -> Self {
        Self {
            bytes: Vec::new(),
            pos: 0,
        }
    }

    pub fn from_bytes(bytes: Vec<u8>) -> Self {
        Self { bytes, pos: 0 }
    }

    pub fn write_u8(&mut self, v: u8) {
        self.bytes.push(v);
    }

    pub fn write_bool(&mut self, v: bool) {
        self.bytes.push(u8::from(v));
    }

    pub fn write_i32(&mut self, v: i32) {
        self.bytes.extend_from_slice(&v.to_le_bytes());
    }

    pub fn write_f32(&mut self, v: f32) {
        self.bytes.extend_from_slice(&v.to_le_bytes());
    }

    pub fn write_bytes(&mut self, src: &[u8]) {
        self.bytes.extend_from_slice(src);
    }

    pub fn read_u8(&mut self) -> Option<u8> {
        let b = *self.bytes.get(self.pos)?;
        self.pos += 1;
        Some(b)
    }

    pub fn read_bool(&mut self) -> Option<bool> {
        self.read_u8().map(|b| b != 0)
    }

    pub fn read_i32(&mut self) -> Option<i32> {
        let end = self.pos.checked_add(4)?;
        let slice = self.bytes.get(self.pos..end)?;
        let mut arr = [0u8; 4];
        arr.copy_from_slice(slice);
        self.pos = end;
        Some(i32::from_le_bytes(arr))
    }

    pub fn read_f32(&mut self) -> Option<f32> {
        let end = self.pos.checked_add(4)?;
        let slice = self.bytes.get(self.pos..end)?;
        let mut arr = [0u8; 4];
        arr.copy_from_slice(slice);
        self.pos = end;
        Some(f32::from_le_bytes(arr))
    }

    pub fn read_fixed<const N: usize>(&mut self) -> Option<[u8; N]> {
        let end = self.pos.checked_add(N)?;
        let slice = self.bytes.get(self.pos..end)?;
        let mut arr = [0u8; N];
        arr.copy_from_slice(slice);
        self.pos = end;
        Some(arr)
    }
}

/// Safe little-endian buffer cursor for `SaveGameSave`/`SaveGameLoad` (`void **buf`).
fn write_le_u8(buf: &mut [u8], offset: usize, v: u8) -> bool {
    if let Some(slot) = buf.get_mut(offset) {
        *slot = v;
        true
    } else {
        false
    }
}

fn write_le_i32(buf: &mut [u8], offset: usize, v: i32) -> bool {
    let Some(end) = offset.checked_add(4) else {
        return false;
    };
    if let Some(slice) = buf.get_mut(offset..end) {
        slice.copy_from_slice(&v.to_le_bytes());
        true
    } else {
        false
    }
}

fn write_le_u32(buf: &mut [u8], offset: usize, v: u32) -> bool {
    let Some(end) = offset.checked_add(4) else {
        return false;
    };
    if let Some(slice) = buf.get_mut(offset..end) {
        slice.copy_from_slice(&v.to_le_bytes());
        true
    } else {
        false
    }
}

fn write_le_f32(buf: &mut [u8], offset: usize, v: f32) -> bool {
    let Some(end) = offset.checked_add(4) else {
        return false;
    };
    if let Some(slice) = buf.get_mut(offset..end) {
        slice.copy_from_slice(&v.to_le_bytes());
        true
    } else {
        false
    }
}

fn write_le_vec3(buf: &mut [u8], offset: usize, v: Vec3) -> bool {
    write_le_f32(buf, offset, v.x)
        && write_le_f32(buf, offset + 4, v.y)
        && write_le_f32(buf, offset + 8, v.z)
}

fn read_le_u8(buf: &[u8], offset: usize) -> Option<u8> {
    buf.get(offset).copied()
}

fn read_le_i32(buf: &[u8], offset: usize) -> Option<i32> {
    let end = offset.checked_add(4)?;
    let slice = buf.get(offset..end)?;
    let mut arr = [0u8; 4];
    arr.copy_from_slice(slice);
    Some(i32::from_le_bytes(arr))
}

fn read_le_u32(buf: &[u8], offset: usize) -> Option<u32> {
    let end = offset.checked_add(4)?;
    let slice = buf.get(offset..end)?;
    let mut arr = [0u8; 4];
    arr.copy_from_slice(slice);
    Some(u32::from_le_bytes(arr))
}

fn read_le_f32(buf: &[u8], offset: usize) -> Option<f32> {
    let end = offset.checked_add(4)?;
    let slice = buf.get(offset..end)?;
    let mut arr = [0u8; 4];
    arr.copy_from_slice(slice);
    Some(f32::from_le_bytes(arr))
}

fn read_le_vec3(buf: &[u8], offset: usize) -> Option<Vec3> {
    Some(Vec3::new(
        read_le_f32(buf, offset)?,
        read_le_f32(buf, offset + 4)?,
        read_le_f32(buf, offset + 8)?,
    ))
}

/// Dynamic collision entry matching `tDynamicCollObject` (`g_colls.h:113-135`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct DynamicCollObject {
    pub coll_type: u32,
    pub frame_id: Option<u32>,
    pub flags: u32,
    pub bsphere: BSphere,
    pub bbox: BBox,
    pub matrix: Mat4,
    pub inv_matrix: Mat4,
    pub owner_id: Option<u32>,
}

/// Packed hit parameters for `C_actor::Hit` (avoids >7 positional parameters).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct HitEvent {
    pub hit_type: i32,
    pub v1: Vec3,
    pub v2: Vec3,
    pub v3: Vec3,
    pub damage: f32,
    pub attacker_id: Option<u32>,
    pub attacker_type: i32,
    pub extra: u32,
    pub hit_frame_property: Option<String>,
    pub hit_frame_name: Option<String>,
}

/// Packed collision parameters for `C_actor::Collision`.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct CollisionEvent {
    pub actor_id: u32,
    pub actor_type: i32,
    pub actor_frame_id: Option<u32>,
    pub v1: Vec3,
    pub v2: Vec3,
    pub v3: Vec3,
    pub force: f32,
}

/// Blood particle request matching `C_blood_manager::AddBlood`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BloodDropRequest {
    pub pos: Vec3,
    pub dir: Vec3,
    pub scale: f32,
    pub kind: i32,
    pub pool: bool,
}

/// Track decal request matching `C_game::CreateTrackEffect`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TrackEffectRequest {
    pub pos: Vec3,
    pub normal: Vec3,
    pub dir: Vec3,
    pub size: Vec3,
    pub texture: i32,
    pub alpha: f32,
}

/// Lightweight scene frame representation matching `I3D_frame` / `I3D_model` / `I3D_dummy`.
#[derive(Debug, Clone, PartialEq)]
pub struct SimpleFrame {
    pub id: u32,
    pub name: String,
    pub frame_type: u32,
    pub property: String,
    pub vis_flags: u32,
    pub on: bool,
    pub parent_id: Option<u32>,
    pub pos: Vec3,
    pub rot: Quat,
    pub scale: Vec3,
    pub matrix: Mat4,
    pub bvol: BVolume,
    pub dummy_bbox: BBox,
    pub ref_count: u32,
    pub callback_mask: u32,
    pub has_callback: bool,
    pub actor_owner: Option<u32>,
    pub tick_total: u32,
    pub update_count: u32,
    pub debustized: bool,
    pub children: Vec<SimpleFrame>,
}

impl Default for SimpleFrame {
    fn default() -> Self {
        Self {
            id: 1,
            name: String::new(),
            frame_type: FRAME_MODEL,
            property: String::new(),
            vis_flags: VISF_PROJECTOR,
            on: true,
            parent_id: None,
            pos: Vec3::ZERO,
            rot: Quat::IDENTITY,
            scale: Vec3::ONE,
            matrix: Mat4::IDENTITY,
            bvol: BVolume {
                bbox: BBox {
                    min: Vec3::new(-0.5, -0.5, -0.5),
                    max: Vec3::new(0.5, 0.5, 0.5),
                },
                bsphere: BSphere {
                    pos: Vec3::ZERO,
                    radius: 0.866_025_4,
                },
            },
            dummy_bbox: BBox {
                min: Vec3::new(-0.5, -0.5, -0.5),
                max: Vec3::new(0.5, 0.5, 0.5),
            },
            ref_count: 1,
            callback_mask: 0,
            has_callback: false,
            actor_owner: None,
            tick_total: 0,
            update_count: 0,
            debustized: false,
            children: Vec::new(),
        }
    }
}

impl SimpleFrame {
    pub fn world_pos(&self) -> Vec3 {
        self.matrix.row(3)
    }

    pub fn dir(&self) -> Vec3 {
        self.matrix.row(2).normalized()
    }

    pub fn world_scale(&self) -> Vec3 {
        self.scale
    }

    pub fn set_pos(&mut self, p: Vec3) {
        self.pos = p;
        self.matrix.set_row(3, p);
    }

    pub fn set_rot(&mut self, q: Quat) {
        self.rot = q;
        let rm = q.rotation_matrix();
        for r in 0..3 {
            let s = match r {
                0 => self.scale.x,
                1 => self.scale.y,
                _ => self.scale.z,
            };
            self.matrix.set_row(r, rm.row(r) * s);
        }
    }

    pub fn set_dir(&mut self, dir: Vec3, _roll: f32) {
        self.matrix.set_dir_up(dir, Vec3::UNIT_Y);
    }

    pub fn set_dir1(&mut self, dir: Vec3, up: Vec3) {
        self.matrix.set_dir_up(dir, up);
    }

    pub fn update(&mut self) {
        self.update_count = self.update_count.saturating_add(1);
    }

    pub fn tick(&mut self, dt: u32) {
        self.tick_total = self.tick_total.saturating_add(dt);
    }

    pub fn find_child_mut(&mut self, name: &str) -> Option<&mut SimpleFrame> {
        for child in &mut self.children {
            if child.name == name {
                return Some(child);
            }
            if let Some(found) = child.find_child_mut(name) {
                return Some(found);
            }
        }
        None
    }

    pub fn find_child(&self, name: &str) -> Option<&SimpleFrame> {
        for child in &self.children {
            if child.name == name {
                return Some(child);
            }
            if let Some(found) = child.find_child(name) {
                return Some(found);
            }
        }
        None
    }

    pub fn debustize(&mut self) {
        if self.frame_type == FRAME_VISUAL {
            self.debustized = true;
            self.vis_flags &= !VISF_PROJECTOR;
        }
        for child in self.children.iter_mut().rev() {
            child.debustize();
        }
    }
}

/// Shared `C_actor` base state embedded in Dog, DynObject, and Door parity actors.
#[derive(Debug, Clone, PartialEq)]
pub struct ActorBase {
    pub id: u32,
    pub actor_type: i32,
    pub act_state: i32,
    pub act_flags: i32,
    pub number: i32,
    pub alive: bool,
    pub dead: bool,
    pub rendered: bool,
    pub not_saved: bool,
    pub frame_actor_set: bool,
    pub pos: Vec3,
    pub dir: Vec3,
    pub saved_on: bool,
    pub saved_pos: Vec3,
    pub saved_rot: Quat,
    pub saved_parent: Option<u32>,
}

impl ActorBase {
    pub fn new(id: u32, actor_type: i32) -> Self {
        Self {
            id,
            actor_type,
            act_state: ACTSTATE_ACTIVE,
            act_flags: 0,
            number: 0,
            alive: true,
            dead: false,
            rendered: false,
            not_saved: false,
            frame_actor_set: false,
            pos: Vec3::ZERO,
            dir: Vec3::UNIT_Z,
            saved_on: true,
            saved_pos: Vec3::ZERO,
            saved_rot: Quat::IDENTITY,
            saved_parent: None,
        }
    }

    /// Faithful `C_actor::SetActState` (`C_actor.cpp:1429`): `ACTSTATE_NONE` is sticky until `Rebirth`.
    pub fn set_act_state(&mut self, state: i32, state_changed: &mut bool) {
        if self.act_state == ACTSTATE_NONE || self.act_state == state {
            return;
        }
        *state_changed = true;
        self.act_state = state;
    }

    /// Faithful `C_actor::Init` (`C_actor.cpp:940`).
    pub fn init_actor(&mut self, frame: &mut SimpleFrame, last_actor_number: &mut i32) -> bool {
        if let Some(owner) = frame.actor_owner {
            if owner != self.id {
                return false;
            }
        }
        frame.actor_owner = None;
        *last_actor_number += 1;
        self.number = *last_actor_number;
        if let Some(t) = frame.find_child_mut("targetE") {
            if t.frame_type == FRAME_TARGET {
                t.on = false;
            }
        }
        if let Some(t) = frame.find_child_mut("targetN") {
            if t.frame_type == FRAME_TARGET {
                t.on = false;
            }
        }
        self.act_state = ACTSTATE_ACTIVE;
        true
    }

    /// Faithful `C_actor::GameInit` (`C_actor.cpp:995`).
    pub fn game_init_actor(&mut self, frame: Option<&mut SimpleFrame>) {
        self.act_state = ACTSTATE_ACTIVE;
        self.not_saved = self.actor_type == ACTOR_ACTOR;
        if let Some(frm) = frame {
            if frm.actor_owner.is_some() {
                self.frame_actor_set = false;
            } else {
                self.frame_actor_set = true;
                frm.actor_owner = Some(self.id);
            }
            self.saved_on = frm.on;
            self.saved_pos = frm.pos;
            self.saved_rot = frm.rot;
            self.saved_parent = frm.parent_id;
            self.pos = frm.pos;
            self.dir = frm.dir();
        } else {
            self.pos = Vec3::ZERO;
            self.dir = Vec3::UNIT_Z;
        }
        self.dead = false;
        self.alive = true;
        self.rendered = false;
    }

    /// Faithful `C_actor::GameDone` (`C_actor.cpp:1070`).
    pub fn game_done_actor(&mut self, frame: Option<&mut SimpleFrame>) {
        if let Some(frm) = frame {
            frm.on = true;
            frm.parent_id = self.saved_parent;
            frm.set_pos(self.saved_pos);
            frm.set_rot(self.saved_rot);
            frm.update();
            frm.on = self.saved_on;
            if self.frame_actor_set && frm.actor_owner.is_some() {
                frm.actor_owner = None;
            }
        }
    }

    /// Faithful `C_actor::SaveGameSave` header (`C_actor.cpp:1220`, 13 bytes, non-car actors).
    pub fn save_game_header(&self, frame_on: bool, buf: &mut [u8], cursor: &mut usize) -> bool {
        let off = *cursor;
        let ok = write_le_u8(buf, off, ACTOR_SAVEGAME_VERSION)
            && write_le_u8(buf, off + 1, self.act_state as u8)
            && write_le_i32(buf, off + 2, self.number)
            && write_le_u8(buf, off + 6, u8::from(self.alive))
            && write_le_u8(buf, off + 7, u8::from(self.dead))
            && write_le_u8(buf, off + 8, u8::from(frame_on))
            && write_le_i32(buf, off + 9, 0);
        if ok {
            *cursor += ACTOR_SAVEGAME_SIZE;
        }
        ok
    }

    /// Faithful `C_actor::SaveGameLoad` header (`C_actor.cpp:1272`, 13 bytes, non-car actors).
    pub fn load_game_header(
        &mut self,
        frame: Option<&mut SimpleFrame>,
        buf: &[u8],
        cursor: &mut usize,
        state_changed: &mut bool,
    ) -> bool {
        let off = *cursor;
        let Some(ver) = read_le_u8(buf, off) else {
            return false;
        };
        if ver != ACTOR_SAVEGAME_VERSION {
            return false;
        }
        let Some(state) = read_le_u8(buf, off + 1) else {
            return false;
        };
        let Some(number) = read_le_i32(buf, off + 2) else {
            return false;
        };
        let Some(alive) = read_le_u8(buf, off + 6) else {
            return false;
        };
        let Some(dead) = read_le_u8(buf, off + 7) else {
            return false;
        };
        let Some(frame_on) = read_le_u8(buf, off + 8) else {
            return false;
        };
        if read_le_i32(buf, off + 9).is_none() {
            return false;
        }
        self.number = number;
        self.dead = dead != 0;
        self.alive = alive != 0;
        if let Some(frm) = frame {
            frm.on = frame_on != 0;
        }
        self.set_act_state(i32::from(state), state_changed);
        *cursor += ACTOR_SAVEGAME_SIZE;
        true
    }
}

// ============================================================================
// Section 1: C_dog (`game/actors/C_dog.cpp`, 14 functions)
// ============================================================================

/// Dog AI state enum matching `C_dog::E_state` (`C_dog.h:68-88`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[repr(i32)]
pub enum DogState {
    Run = 0,
    Walk = 1,
    Bark = 2,
    Sit = 3,
    Random = 4,
    NearestNode = 5,
    Chase = 6,
    Bite = 7,
    FaceEnemy = 8,
    Wait = 9,
    Search = 10,
    State11 = 11,
    #[default]
    Idle = 12,
    Stand = 13,
    Hit = 14,
    Death = 15,
    SitBark = 16,
    Drb = 17,
}

impl DogState {
    pub fn from_i32(v: i32) -> Self {
        match v {
            0 => Self::Run,
            1 => Self::Walk,
            2 => Self::Bark,
            3 => Self::Sit,
            4 => Self::Random,
            5 => Self::NearestNode,
            6 => Self::Chase,
            7 => Self::Bite,
            8 => Self::FaceEnemy,
            9 => Self::Wait,
            10 => Self::Search,
            11 => Self::State11,
            12 => Self::Idle,
            13 => Self::Stand,
            14 => Self::Hit,
            15 => Self::Death,
            16 => Self::SitBark,
            17 => Self::Drb,
            _ => Self::Idle,
        }
    }
}

/// Sound slot state matching `C_dog::sounds[DOG_NUM_SOUNDS]`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct DogSoundSlot {
    pub constructed: bool,
    pub sound_id: i32,
    pub playing: bool,
    pub looping: bool,
    pub linked: bool,
    pub play_count: u32,
}

/// Dog animation state machine matching `C_animations_machine_de_luxe` usage in `C_dog.cpp`.
#[derive(Debug, Clone, PartialEq)]
pub struct DogAnimMachine {
    pub initialized: bool,
    pub active: bool,
    pub current_name: Option<String>,
    pub once: bool,
    pub use_track: bool,
    pub start: f32,
    pub anim_time: u32,
    pub anim_length: u32,
    pub ext_on: bool,
    pub ext_anim_name: Option<String>,
    pub ext_blend: f32,
    pub del_ext_calls: u32,
    pub tick_total: u32,
}

impl Default for DogAnimMachine {
    fn default() -> Self {
        Self {
            initialized: false,
            active: true,
            current_name: None,
            once: false,
            use_track: false,
            start: 0.0,
            anim_time: 0,
            anim_length: 1000,
            ext_on: false,
            ext_anim_name: None,
            ext_blend: 0.0,
            del_ext_calls: 0,
            tick_total: 0,
        }
    }
}

impl DogAnimMachine {
    pub fn init(&mut self) {
        self.initialized = true;
        self.active = true;
    }

    pub fn set_anim(&mut self, name: &str, once: bool, start: f32, use_track: bool) {
        self.current_name = Some(name.to_string());
        self.once = once;
        self.start = start;
        self.use_track = use_track;
        self.active = true;
    }

    pub fn set_extended_anim(&mut self, name: &str, blend: f32) {
        self.ext_on = true;
        self.ext_anim_name = Some(name.to_string());
        self.ext_blend = blend;
    }

    pub fn del_extended_anim(&mut self) {
        self.ext_on = false;
        self.ext_anim_name = None;
        self.del_ext_calls = self.del_ext_calls.saturating_add(1);
    }

    pub fn tick(&mut self, dt: u32) {
        self.tick_total = self.tick_total.saturating_add(dt);
        self.anim_time = self.anim_time.saturating_add(dt);
    }
}

/// Blocked path connection matching `blocked_con` (`jp_ai_main.h:59-65`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct DogBlockedCon {
    pub node: u32,
    pub blocked_node: u32,
    pub conn: u32,
    pub time: u32,
}

/// Web graph connection matching `C_web_connection`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DogWebConn {
    pub node: u16,
    pub flags: u16,
    pub distance: f32,
}

/// Web graph node matching `C_web_node`.
#[derive(Debug, Clone, PartialEq)]
pub struct DogWebNode {
    pub pos: Vec3,
    pub flags: u16,
    pub conns: Vec<DogWebConn>,
}

/// Web graph matching `C_web_path`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct DogWebPath {
    pub nodes: Vec<DogWebNode>,
}

impl DogWebPath {
    pub fn get_near_node(&self, pos: Vec3, max_dist: f32, flags: u16) -> i32 {
        let mut best_idx: i32 = -1;
        let mut best_sq = if max_dist < 0.0 {
            f32::MAX
        } else {
            max_dist * max_dist
        };
        for (i, node) in self.nodes.iter().enumerate() {
            if flags != WEB_NODES_ANY && (node.flags & flags) == 0 {
                continue;
            }
            let d = (node.pos - pos).magnitude_sq();
            if d < best_sq {
                best_sq = d;
                best_idx = i as i32;
            }
        }
        best_idx
    }
}

/// Waypoint entry in `ai_path`.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct DogPathNode {
    pub pos: Vec3,
    pub web_node: i32,
}

/// Special door point on `ai_path`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DogPathSpecial {
    pub name: String,
    pub door_open: bool,
}

/// Path state matching `ai_path` usage in `C_dog.cpp`.
#[derive(Debug, Clone, PartialEq)]
pub struct DogAiPath {
    pub state: i32,
    pub nodes: Vec<DogPathNode>,
    pub node_index: usize,
    pub target: Vec3,
    pub reach_sq: f32,
    pub special: Option<DogPathSpecial>,
    pub blocked: DogBlockedCon,
    pub spec_result: i32,
    pub spec_after_advance: i32,
    pub update_count: u32,
}

impl Default for DogAiPath {
    fn default() -> Self {
        Self {
            state: AIPATH_NORMAL,
            nodes: Vec::new(),
            node_index: 0,
            target: Vec3::ZERO,
            reach_sq: 0.09,
            special: None,
            blocked: DogBlockedCon::default(),
            spec_result: UPDATESPEC_NORMAL,
            spec_after_advance: UPDATESPEC_NORMAL,
            update_count: 0,
        }
    }
}

impl DogAiPath {
    pub fn is_last_normal_waypoint(&self) -> bool {
        self.node_index + 1 >= self.nodes.len()
    }

    pub fn get_next_normal_waypoint(&mut self) {
        if self.node_index + 1 < self.nodes.len() {
            self.node_index += 1;
            if let Some(n) = self.nodes.get(self.node_index) {
                self.target = n.pos;
            }
            self.state = AIPATH_NORMAL;
        } else {
            self.state = AIPATH_END;
        }
    }

    pub fn get_normal_waypoint(&mut self) {
        if let Some(n) = self.nodes.get(self.node_index) {
            self.target = n.pos;
            self.state = AIPATH_NORMAL;
        } else {
            self.state = AIPATH_END;
        }
    }

    pub fn get_next_spec_waypoint(&mut self) {
        if self.state == AIPATH_SPECIAL {
            self.state = AIPATH_END;
        } else {
            self.state = AIPATH_SPECIAL;
        }
    }
}

/// Player snapshot visible to `C_dog` (`TestEnemy`, `Hit`, `AI`, `SaveGameLoad`).
#[derive(Debug, Clone, PartialEq)]
pub struct DogEnemySnapshot {
    pub actor_id: u32,
    pub pos: Vec3,
    pub in_car: bool,
    pub dead: bool,
}

/// Dropped dog-head weapon record spawned by `C_dog::LoseHead`.
#[derive(Debug, Clone, PartialEq)]
pub struct DroppedDogHead {
    pub model_file: String,
    pub pos: Vec3,
    pub dir: Vec3,
    pub weight: f32,
    pub friction: f32,
    pub velocity: Vec3,
    pub item_id: u16,
}

/// Host world environment for `DogActor` methods & `dog_notify_callback`.
#[derive(Debug, Clone)]
pub struct DogEnv {
    pub web_path: DogWebPath,
    pub game_time: u32,
    pub game_effects: i32,
    pub player: Option<DogEnemySnapshot>,
    pub camera_world_pos: Vec3,
    pub rng_state: u32,
    pub forced_rnd_ints: Vec<i32>,
    pub line_h_blocked: bool,
    pub line_v_hit: Option<(Vec3, Vec3)>,
    pub sphere_b_hit: Option<(Vec3, Vec3)>,
    pub path_succeeds: bool,
    pub custom_path: Option<DogAiPath>,
    pub sound_construct_ok: bool,
    pub ext_anim_end_time: u32,
    pub death_anim_end_time: u32,
    pub act_state_changed: bool,
    pub dyn_inserted: Vec<DynamicCollObject>,
    pub dyn_erased: usize,
    pub dyn_updated: usize,
    pub blood_drops: Vec<BloodDropRequest>,
    pub track_effects: Vec<TrackEffectRequest>,
    pub lightness_added: Vec<(u32, Option<String>, Vec3)>,
    pub lightness_deleted: Vec<Option<String>>,
    pub dropped_heads: Vec<DroppedDogHead>,
    pub entity_hit_infos: Vec<(u32, i32, f32)>,
    pub enemy_bite_hits: Vec<(u32, i32, Vec3, f32)>,
    pub scene_sector_updates: u32,
    pub death_anim_replayed: bool,
}

impl Default for DogEnv {
    fn default() -> Self {
        Self {
            web_path: DogWebPath::default(),
            game_time: 0,
            game_effects: OPTION_HIGH,
            player: None,
            camera_world_pos: Vec3::ZERO,
            rng_state: 1,
            forced_rnd_ints: Vec::new(),
            line_h_blocked: false,
            line_v_hit: None,
            sphere_b_hit: None,
            path_succeeds: true,
            custom_path: None,
            sound_construct_ok: true,
            ext_anim_end_time: 1200,
            death_anim_end_time: 1500,
            act_state_changed: false,
            dyn_inserted: Vec::new(),
            dyn_erased: 0,
            dyn_updated: 0,
            blood_drops: Vec::new(),
            track_effects: Vec::new(),
            lightness_added: Vec::new(),
            lightness_deleted: Vec::new(),
            dropped_heads: Vec::new(),
            entity_hit_infos: Vec::new(),
            enemy_bite_hits: Vec::new(),
            scene_sector_updates: 0,
            death_anim_replayed: false,
        }
    }
}

impl DogEnv {
    fn next_rand_u15(&mut self) -> u32 {
        self.rng_state = self
            .rng_state
            .wrapping_mul(214_013)
            .wrapping_add(2_531_011);
        (self.rng_state >> 16) & 0x7fff
    }

    pub fn rnd_int(&mut self, n: i32) -> i32 {
        if n < 1 {
            return 0;
        }
        if !self.forced_rnd_ints.is_empty() {
            return self.forced_rnd_ints.remove(0) % n;
        }
        (self.next_rand_u15() as i32) % n
    }

    pub fn rnd_f32(&mut self) -> f32 {
        self.next_rand_u15() as f32 / 32767.0
    }
}

/// Faithful pure-std behavioral model of `C_dog` (`game/actors/C_dog.h`, `C_dog.cpp`).
#[derive(Debug, Clone)]
pub struct DogActor {
    pub base: ActorBase,
    pub frame: Option<SimpleFrame>,
    pub walk_speed: f32,
    pub run_speed: f32,
    pub acceleration: f32,
    pub max_energy: f32,
    pub damage: f32,
    pub attack_range: f32,
    pub aggressive: bool,
    pub bloody_paws: bool,
    pub sound_ids: [i32; DOG_NUM_SOUNDS],
    pub sounds: [Option<DogSoundSlot>; DOG_NUM_SOUNDS],
    pub state: DogState,
    pub move_dir: Vec3,
    pub energy: f32,
    pub speed: f32,
    pub unknown_d8: i32,
    pub anim: u32,
    pub next_anim: u32,
    pub anim_once: bool,
    pub anim_use_track: bool,
    pub ticks_anim: bool,
    pub ext_anim_started: bool,
    pub anim_machine: DogAnimMachine,
    pub ext_anim: Option<String>,
    pub anim_timer: GameTimer,
    pub blood_timer: GameTimer,
    pub wait_timer: GameTimer,
    pub colls: [Option<DynamicCollObject>; 2],
    pub goal: Vec3,
    pub ground_normal: Vec3,
    pub inv_matrix: Mat4,
    pub matrix: Mat4,
    pub node: Option<usize>,
    pub last_node: Option<usize>,
    pub ground_timer: GameTimer,
    pub enemy_timer: GameTimer,
    pub idle_timer: GameTimer,
    pub enemy_id: Option<u32>,
    pub path: Option<DogAiPath>,
    pub blocked_cons: Vec<DogBlockedCon>,
    pub blood_drops: u8,
    pub track_steps_max: u8,
    pub track_steps: u8,
    pub looks_for_enemy: bool,
}

impl Default for DogActor {
    fn default() -> Self {
        Self::new(1)
    }
}

impl DogActor {
    /// Faithful `C_dog::C_dog` defaults (`C_dog.cpp:42-88`).
    pub fn new(id: u32) -> Self {
        Self {
            base: ActorBase::new(id, ACTOR_DOG),
            frame: Some(SimpleFrame::default()),
            walk_speed: 1.0,
            run_speed: 5.5,
            acceleration: 4.0,
            max_energy: 100.0,
            damage: 40.0,
            attack_range: 20.0,
            aggressive: true,
            bloody_paws: false,
            sound_ids: [0x7f, 0x7f, 0x7e, 0x81, 0x80],
            sounds: [None, None, None, None, None],
            state: DogState::Idle,
            move_dir: Vec3::UNIT_Z,
            energy: 100.0,
            speed: 0.0,
            unknown_d8: 0,
            anim: 0,
            next_anim: 0,
            anim_once: false,
            anim_use_track: false,
            ticks_anim: false,
            ext_anim_started: false,
            anim_machine: DogAnimMachine::default(),
            ext_anim: None,
            anim_timer: GameTimer::new(0),
            blood_timer: GameTimer::new(2000),
            wait_timer: GameTimer::default(),
            colls: [None, None],
            goal: Vec3::ZERO,
            ground_normal: Vec3::UNIT_Y,
            inv_matrix: Mat4::IDENTITY,
            matrix: Mat4::IDENTITY,
            node: None,
            last_node: None,
            ground_timer: GameTimer::default(),
            enemy_timer: GameTimer::new(1000),
            idle_timer: GameTimer::new(0),
            enemy_id: None,
            path: None,
            blocked_cons: Vec::new(),
            blood_drops: 10,
            track_steps_max: 10,
            track_steps: 10,
            looks_for_enemy: false,
        }
    }

    pub fn is_bloody_paws(&self) -> bool {
        self.bloody_paws
    }

    /// `C_dog::SaveData` (`0x004342d0`, RVA `0x342d0`, `C_dog.cpp:95`).
    pub fn save_data(&self, chunk: &mut ChunkBuffer) -> bool {
        chunk.write_u8(DOG_DATA_VERSION);
        chunk.write_f32(self.walk_speed);
        chunk.write_f32(self.run_speed);
        chunk.write_f32(self.acceleration);
        chunk.write_f32(self.max_energy);
        for &sid in &self.sound_ids {
            chunk.write_i32(sid);
        }
        chunk.write_f32(self.damage);
        chunk.write_f32(self.attack_range);
        chunk.write_bool(self.aggressive);
        true
    }

    /// `C_dog::LoadData` (`0x00434410`, RVA `0x34410`, `C_dog.cpp:111`).
    pub fn load_data(&mut self, chunk: &mut ChunkBuffer) -> bool {
        if chunk.read_u8().is_none() {
            return false;
        }
        let Some(walk_speed) = chunk.read_f32() else {
            return false;
        };
        let Some(run_speed) = chunk.read_f32() else {
            return false;
        };
        let Some(acceleration) = chunk.read_f32() else {
            return false;
        };
        let Some(max_energy) = chunk.read_f32() else {
            return false;
        };
        let mut sound_ids = [0i32; DOG_NUM_SOUNDS];
        for slot in &mut sound_ids {
            let Some(v) = chunk.read_i32() else {
                return false;
            };
            *slot = v;
        }
        let Some(damage) = chunk.read_f32() else {
            return false;
        };
        let Some(attack_range) = chunk.read_f32() else {
            return false;
        };
        let Some(aggressive) = chunk.read_bool() else {
            return false;
        };
        self.walk_speed = walk_speed;
        self.run_speed = run_speed;
        self.acceleration = acceleration;
        self.max_energy = max_energy;
        self.sound_ids = sound_ids;
        self.damage = damage;
        self.attack_range = attack_range;
        self.aggressive = aggressive;
        true
    }

    /// `C_dog::DuplicateFrom` (`0x00434630`, RVA `0x34630`, `C_dog.cpp:127`).
    pub fn duplicate_from(&mut self, src: &Self) {
        self.walk_speed = src.walk_speed;
        self.run_speed = src.run_speed;
        self.acceleration = src.acceleration;
        self.max_energy = src.max_energy;
        self.sound_ids = src.sound_ids;
        self.damage = src.damage;
        self.attack_range = src.attack_range;
        self.aggressive = src.aggressive;
    }

    /// `C_dog::GameInit` (`0x00434690`, RVA `0x34690`, `C_dog.cpp:141`).
    pub fn game_init(&mut self, env: &mut DogEnv) {
        self.base.game_init_actor(self.frame.as_mut());
        self.state = DogState::Idle;
        self.anim_machine.init();
        self.ticks_anim = true;
        let near = env.web_path.get_near_node(self.base.pos, -1.0, WEB_NODES_ANY);
        if near >= 0 && (near as usize) < env.web_path.nodes.len() {
            let idx = near as usize;
            self.node = Some(idx);
            self.goal = env.web_path.nodes[idx].pos;
        } else {
            self.node = None;
        }
        self.next_anim = DOGANIM_STAND;
        self.anim = DOGANIM_BREATH;
        self.anim_once = false;
        self.anim_use_track = false;
        self.ext_anim_started = false;
        self.last_node = None;
        self.energy = self.max_energy;

        let mut bv = BVolume::default();
        let mut frame_id = None;
        let mut frame_mat = Mat4::IDENTITY;
        if let Some(frm) = self.frame.as_mut() {
            frame_id = Some(frm.id);
            frame_mat = frm.matrix;
            self.inv_matrix = frame_mat;
            self.inv_matrix.invert();
            for child in frm.children.iter_mut().rev() {
                if child.frame_type == FRAME_VISUAL {
                    child.vis_flags &= !VISF_PROJECTOR;
                }
            }
            bv = frm.bvol;
        }
        let c0 = DynamicCollObject {
            coll_type: DYNCOLL_SPHERE,
            frame_id,
            flags: DYNCOLLF_DOG_PUMPER | DYNCOLLF_UPPER,
            bsphere: BSphere {
                pos: self.base.pos,
                radius: bv.bsphere.radius,
            },
            bbox: BBox::default(),
            matrix: frame_mat,
            inv_matrix: self.inv_matrix,
            owner_id: Some(self.base.id),
        };
        let c1 = DynamicCollObject {
            coll_type: DYNCOLL_OBB,
            frame_id,
            flags: DYNCOLLF_DOG_PUMPER | DYNCOLLF_LOWER,
            bsphere: BSphere {
                pos: self.base.pos,
                radius: bv.bsphere.radius,
            },
            bbox: bv.bbox,
            matrix: frame_mat,
            inv_matrix: self.inv_matrix,
            owner_id: Some(self.base.id),
        };
        env.dyn_inserted.push(c0.clone());
        env.dyn_inserted.push(c1.clone());
        self.colls = [Some(c0), Some(c1)];

        self.set_anim(0.0);
        self.ground(0xe6, env);

        self.move_dir = self.base.dir;
        let mut base_child_name = None;
        if let Some(frm) = self.frame.as_mut() {
            frm.set_pos(self.base.pos);
            frm.set_dir(self.move_dir, 0.0);
            frm.update();
            if let Some(notify) = frm.find_child_mut("notify") {
                notify.has_callback = true;
                notify.callback_mask = CBM_ANIMNOTE;
            }
            frm.debustize();
            if let Some(base_f) = frm.find_child("base") {
                base_child_name = Some(base_f.name.clone());
            }
        }
        self.enemy_id = None;
        self.init_sounds(env);
        self.blocked_cons.clear();
        if let Some(idx) = self.node {
            if let Some(n) = env.web_path.nodes.get(idx) {
                let p = n.pos;
                self.update_path(p, env);
            }
        }
        self.blood_timer.reset(2000);
        env.lightness_added
            .push((self.base.id, base_child_name, Vec3::new(0.0, 0.5, 0.5)));
        self.blood_drops = 0;
        self.bloody_paws = false;
        self.track_steps_max = 10;
        self.track_steps = 10;
        self.looks_for_enemy = self.aggressive;
        self.idle_timer.reset(0);
    }

    /// `C_dog::GameDone` (`0x00434b70`, RVA `0x34b70`, `C_dog.cpp:237`).
    pub fn game_done(&mut self, env: &mut DogEnv) {
        for slot in &mut self.colls {
            if slot.take().is_some() {
                env.dyn_erased = env.dyn_erased.saturating_add(1);
            }
        }
        self.release_sounds();
        if let Some(frm) = self.frame.as_mut() {
            if let Some(notify) = frm.find_child_mut("notify") {
                notify.has_callback = false;
                notify.callback_mask = CBM_ANIMNOTE;
            }
            if let Some(head_f) = frm.find_child_mut("f") {
                head_f.scale = Vec3::ONE;
                head_f.update();
            }
        }
        self.blocked_cons.clear();
        self.base.game_done_actor(self.frame.as_mut());
    }

    /// `C_dog::Hit` (`0x004352a0`, RVA `0x352a0`, `C_dog.cpp:309`).
    pub fn hit(&mut self, ev: &HitEvent, env: &mut DogEnv) -> bool {
        if self.anim_machine.ext_on {
            self.anim_machine.del_extended_anim();
        }
        self.energy -= ev.damage;
        self.looks_for_enemy = true;
        if let Some(att_id) = ev.attacker_id {
            if ev.attacker_type == ACTOR_ENTITY {
                env.entity_hit_infos.push((att_id, ev.hit_type, ev.damage));
            }
            if let Some(ref player) = env.player {
                if player.actor_id == att_id {
                    self.enemy_id = Some(att_id);
                }
            }
        }
        if self.energy > 0.0 {
            self.choose_action(DogState::Hit, 0, env);
        } else {
            self.choose_action(DogState::Death, 0, env);
        }
        if ev.hit_type == HIT_SHOT {
            if env.game_effects > OPTION_LOW {
                let spread = Vec3::new(env.rnd_f32(), env.rnd_f32(), env.rnd_f32());
                let mut blood_dir = (ev.v1 + spread * 0.3).normalized();
                let blood_pos = ev.v2 + blood_dir * 0.3;
                blood_dir *= 3.0;
                self.blood_drops = self.blood_drops.wrapping_add(1);
                if self.blood_drops < 10 {
                    env.blood_drops.push(BloodDropRequest {
                        pos: blood_pos,
                        dir: blood_dir,
                        scale: 0.7,
                        kind: 0,
                        pool: false,
                    });
                }
            }
        } else if ev.hit_type == HIT_EXPLOSION {
            self.lose_head(ev.v1, env);
        }
        if env.game_effects > OPTION_LOW
            && self.energy <= 0.0
            && env.game_effects > OPTION_MEDIUM
        {
            let world_pos = self
                .frame
                .as_ref()
                .map_or(self.base.pos, SimpleFrame::world_pos);
            let blood_pos = world_pos + Vec3::new(0.0, 0.5, 0.0);
            let blood_dir = Vec3::new(0.0, -1.0, 0.01);
            self.blood_drops = self.blood_drops.wrapping_add(1);
            if self.blood_drops < 10 {
                env.blood_drops.push(BloodDropRequest {
                    pos: blood_pos,
                    dir: blood_dir,
                    scale: 1.5,
                    kind: 0,
                    pool: false,
                });
            }
        }
        self.set_anim(0.0);
        let needs_bark = match &self.sounds[3] {
            Some(s) => !s.playing,
            None => false,
        };
        if needs_bark {
            self.init_sound(3, env);
            if let Some(s) = self.sounds[3].as_mut() {
                s.playing = true;
                s.play_count = s.play_count.saturating_add(1);
            }
        }
        true
    }

    /// `C_dog::AI` (`0x004356e0`, RVA `0x356e0`, `C_dog.cpp:378`).
    pub fn ai(&mut self, time: u32, env: &mut DogEnv) {
        match self.state {
            DogState::Chase => {
                if let Some(enemy_pos) = env.player.as_ref().map(|p| p.pos) {
                    if (enemy_pos - self.goal).magnitude() > 0.3
                        && !self.update_path(enemy_pos, env)
                    {
                        self.enemy_id = None;
                        self.enemy_timer.reset(4000);
                        self.choose_action(DogState::NearestNode, 0, env);
                    } else if (self.base.pos - enemy_pos).magnitude() < 1.3 {
                        if !env.line_h_blocked {
                            self.state = DogState::FaceEnemy;
                        } else {
                            self.return_from_attack_ai(env);
                        }
                    } else {
                        match self.solve_path(time, env) {
                            2 => {
                                self.enemy_id = None;
                                self.enemy_timer.reset(4000);
                                self.return_from_attack_ai(env);
                            }
                            1 => {
                                if !self.update_path(enemy_pos, env) {
                                    self.enemy_id = None;
                                    self.enemy_timer.reset(4000);
                                    self.return_from_attack_ai(env);
                                }
                            }
                            _ => {}
                        }
                    }
                }
            }
            DogState::FaceEnemy => {
                if self.ai_turn(time, self.goal) {
                    self.state = DogState::Bite;
                    self.next_anim = DOGANIM_ATTACK;
                    self.anim_once = true;
                    self.anim_use_track = false;
                    if env.rnd_int(3) != 0 {
                        if let Some(eid) = self.enemy_id {
                            env.enemy_bite_hits.push((
                                eid,
                                HIT_DOG_BITE,
                                self.move_dir,
                                self.damage,
                            ));
                        }
                    }
                    let play_bite = self.get_sound_not_playing(4, env);
                    if play_bite {
                        self.init_sound(4, env);
                        if let Some(s) = self.get_sound_mut(4, env) {
                            s.playing = true;
                            s.play_count = s.play_count.saturating_add(1);
                        }
                    }
                }
            }
            DogState::Bite => {
                if self.anim_machine.anim_time.saturating_add(250) > self.anim_machine.anim_length {
                    if let Some(s) = self.get_sound_mut(4, env) {
                        if !s.playing {
                            s.playing = false;
                        }
                    }
                    let enemy_dead = env.player.as_ref().is_some_and(|p| p.dead);
                    if enemy_dead {
                        self.choose_action(DogState::Sit, 0, env);
                    } else {
                        self.choose_action(DogState::Chase, 0, env);
                    }
                }
            }
            DogState::Wait => {
                if self.wait_timer.tick(time) {
                    self.choose_action(DogState::Chase, 0, env);
                }
            }
            DogState::Search => match self.solve_path(time, env) {
                1 => {
                    self.test_enemy(env);
                }
                2 => {
                    self.choose_action(DogState::NearestNode, 0, env);
                }
                _ => {}
            },
            DogState::Run | DogState::Walk => match self.solve_path(time, env) {
                1 => self.choose_action(DogState::Random, 4, env),
                2 => self.choose_action(DogState::NearestNode, 0, env),
                _ => {}
            },
            DogState::Bark => {
                if self.anim_machine.anim_time.saturating_add(250) > self.anim_machine.anim_length {
                    self.choose_action(DogState::Random, 2, env);
                }
            }
            DogState::Idle => {
                self.choose_action(DogState::Random, 2, env);
            }
            DogState::Sit => {
                if self.anim_machine.anim_time.saturating_add(250) > self.anim_machine.anim_length {
                    self.choose_action(DogState::SitBark, 0, env);
                }
            }
            DogState::SitBark => {
                if !self.ext_anim_started {
                    if let Some(ref ext) = self.ext_anim {
                        self.anim_machine.set_extended_anim(ext, 0.9);
                    }
                    self.ext_anim_started = true;
                } else if self.anim_timer.tick(time) {
                    self.anim_machine.del_extended_anim();
                    self.ext_anim_started = false;
                    self.ext_anim = None;
                    self.choose_action(DogState::Stand, 0, env);
                }
            }
            DogState::Drb => {
                if self.anim_machine.anim_time.saturating_add(250) > self.anim_machine.anim_length {
                    self.choose_action(DogState::Stand, 0, env);
                }
            }
            DogState::Stand => {
                if self.anim_machine.anim_time.saturating_add(250) > self.anim_machine.anim_length {
                    self.choose_action(DogState::Random, 2, env);
                }
            }
            DogState::Hit => {
                if self.anim_machine.anim_time.saturating_add(250) > self.anim_machine.anim_length {
                    self.test_enemy(env);
                }
            }
            DogState::Death => {
                if self.anim_machine.anim_time >= self.anim_machine.anim_length {
                    self.death(env);
                    self.base
                        .set_act_state(ACTSTATE_NONE, &mut env.act_state_changed);
                }
            }
            DogState::Random | DogState::NearestNode | DogState::State11 => {}
        }

        let spec_action = if let Some(p) = self.path.as_mut() {
            let res = p.spec_result;
            if res == UPDATESPEC_SPECIAL {
                p.get_next_spec_waypoint();
            }
            res
        } else {
            UPDATESPEC_WAIT
        };
        if spec_action == UPDATESPEC_END {
            self.return_from_attack_ai(env);
        }

        self.set_anim(0.0);
        if self.ticks_anim {
            if self.anim_machine.active {
                self.anim_machine.tick(time);
            }
            if let Some(frm) = self.frame.as_mut() {
                frm.tick(time);
            }
        } else {
            self.ticks_anim = true;
        }
    }

    /// `C_dog::Update` (`0x00437070`, RVA `0x37070`, `C_dog.cpp:873`).
    pub fn update(&mut self, time: u32, env: &mut DogEnv) {
        if self.looks_for_enemy && self.enemy_timer.tick(time) && self.state != DogState::Death {
            self.test_enemy(env);
        }
        self.ground(time, env);
        let gn = self.ground_normal;
        let side = gn.cross(self.move_dir);
        self.base.dir = side.cross(gn);
        if let Some(frm) = self.frame.as_mut() {
            frm.set_pos(self.base.pos);
            frm.set_dir(self.base.dir, 0.0);
            self.move_dir = frm.dir();
            frm.update();
            env.scene_sector_updates = env.scene_sector_updates.saturating_add(1);
            self.matrix = frm.matrix;
            self.inv_matrix = frm.matrix;
            self.inv_matrix.invert();
        }
        if self.colls[0].is_some() && self.colls[1].is_some() {
            for c in self.colls.iter_mut().flatten() {
                c.bsphere.pos = self.base.pos;
                c.matrix = self.matrix;
                c.inv_matrix = self.inv_matrix;
            }
            if self.base.act_state != ACTSTATE_NONE {
                env.dyn_updated = env.dyn_updated.saturating_add(2);
            }
        }
        if matches!(self.state, DogState::Walk | DogState::Run) {
            if let Some(p) = self.path.as_mut() {
                p.update_count = p.update_count.saturating_add(1);
            }
        }
        if self.max_energy / 3.0 > self.energy
            && self.blood_timer.tick(time)
            && env.game_effects > OPTION_MEDIUM
        {
            self.blood_timer.reset(2000);
            let world_pos = self
                .frame
                .as_ref()
                .map_or(self.base.pos, SimpleFrame::world_pos);
            let p = world_pos + Vec3::new(0.0, 0.5, 0.0);
            let d = Vec3::new(0.0, -1.0, 0.01);
            self.blood_drops = self.blood_drops.wrapping_add(1);
            if self.blood_drops < 10 {
                env.blood_drops.push(BloodDropRequest {
                    pos: p,
                    dir: d,
                    scale: 1.0,
                    kind: 0,
                    pool: false,
                });
            }
        }
    }

    /// `C_dog::SaveGameGetSize` (`0x00438960`, RVA `0x38960`, `C_dog.cpp:1424`).
    pub fn save_game_get_size(&self) -> usize {
        ACTOR_SAVEGAME_SIZE + DOG_SAVEGAME_SIZE
    }

    /// `C_dog::SaveGameSave` (`0x00438970`, RVA `0x38970`, `C_dog.cpp:1431`).
    ///
    /// Preserves the exact VC6 behavior: `C_actor::SaveGameSave` advances `cursor` by 13,
    /// and `S_dog_savegame` (0x64 bytes) is written at `cursor` without advancing `cursor` further.
    pub fn save_game_save(&self, buf: &mut [u8], cursor: &mut usize) -> bool {
        let frame_on = self.frame.as_ref().is_some_and(|f| f.on);
        if !self.base.save_game_header(frame_on, buf, cursor) {
            return false;
        }
        let off = *cursor;
        if buf.len() < off.saturating_add(DOG_SAVEGAME_SIZE) {
            return false;
        }
        let mut anim_time = if self.anim_machine.anim_length > 0 {
            self.anim_machine.anim_time as f32 / self.anim_machine.anim_length as f32
        } else {
            0.0
        };
        if anim_time > 1.0 {
            anim_time = 0.999;
        }
        let node_i = self.node.map_or(-1, |n| n as i32);
        let last_node_i = self.last_node.map_or(-1, |n| n as i32);

        write_le_u8(buf, off, DOG_SAVEGAME_VERSION)
            && write_le_vec3(buf, off + 0x04, self.base.pos)
            && write_le_vec3(buf, off + 0x10, self.base.dir)
            && write_le_vec3(buf, off + 0x1c, self.goal)
            && write_le_vec3(buf, off + 0x28, self.ground_normal)
            && write_le_f32(buf, off + 0x34, self.energy)
            && write_le_u32(buf, off + 0x38, self.anim)
            && write_le_f32(buf, off + 0x3c, anim_time)
            && write_le_i32(buf, off + 0x40, self.state as i32)
            && write_le_u8(buf, off + 0x44, self.blood_drops)
            && write_le_u8(buf, off + 0x45, u8::from(self.anim_once))
            && write_le_u8(buf, off + 0x46, u8::from(self.anim_use_track))
            && write_le_u8(buf, off + 0x47, u8::from(self.ext_anim_started))
            && write_le_u8(buf, off + 0x48, u8::from(self.looks_for_enemy))
            && write_le_u32(buf, off + 0x4c, self.enemy_timer.period)
            && write_le_u32(buf, off + 0x50, self.enemy_timer.time)
            && write_le_u32(buf, off + 0x54, self.ground_timer.time)
            && write_le_u32(buf, off + 0x58, self.blood_timer.time)
            && write_le_i32(buf, off + 0x5c, node_i)
            && write_le_i32(buf, off + 0x60, last_node_i)
    }

    /// `C_dog::SaveGameLoad` (`0x00438b50`, RVA `0x38b50`, `C_dog.cpp:1471`).
    pub fn save_game_load(&mut self, buf: &[u8], cursor: &mut usize, env: &mut DogEnv) -> bool {
        if !self.base.load_game_header(
            self.frame.as_mut(),
            buf,
            cursor,
            &mut env.act_state_changed,
        ) {
            return false;
        }
        let off = *cursor;
        if buf.len() < off.saturating_add(DOG_SAVEGAME_SIZE) {
            return false;
        }
        let Some(ver) = read_le_u8(buf, off) else {
            return false;
        };
        if ver != DOG_SAVEGAME_VERSION {
            return false;
        }
        let Some(pos) = read_le_vec3(buf, off + 0x04) else {
            return false;
        };
        let Some(dir) = read_le_vec3(buf, off + 0x10) else {
            return false;
        };
        let Some(goal) = read_le_vec3(buf, off + 0x1c) else {
            return false;
        };
        let Some(ground_normal) = read_le_vec3(buf, off + 0x28) else {
            return false;
        };
        let Some(energy) = read_le_f32(buf, off + 0x34) else {
            return false;
        };
        let Some(saved_anim) = read_le_u32(buf, off + 0x38) else {
            return false;
        };
        let Some(anim_time) = read_le_f32(buf, off + 0x3c) else {
            return false;
        };
        let Some(state_i) = read_le_i32(buf, off + 0x40) else {
            return false;
        };
        let Some(blood_drops) = read_le_u8(buf, off + 0x44) else {
            return false;
        };
        let Some(anim_once) = read_le_u8(buf, off + 0x45) else {
            return false;
        };
        let Some(anim_use_track) = read_le_u8(buf, off + 0x46) else {
            return false;
        };
        let Some(ext_anim_started) = read_le_u8(buf, off + 0x47) else {
            return false;
        };
        let Some(looks_for_enemy) = read_le_u8(buf, off + 0x48) else {
            return false;
        };
        let Some(enemy_period) = read_le_u32(buf, off + 0x4c) else {
            return false;
        };
        let Some(enemy_time) = read_le_u32(buf, off + 0x50) else {
            return false;
        };
        let Some(blood_time) = read_le_u32(buf, off + 0x58) else {
            return false;
        };
        let Some(node_i) = read_le_i32(buf, off + 0x5c) else {
            return false;
        };
        let Some(last_node_i) = read_le_i32(buf, off + 0x60) else {
            return false;
        };

        self.base.pos = pos;
        self.base.dir = dir;
        self.goal = goal;
        self.energy = energy;
        self.next_anim = saved_anim;
        self.state = DogState::from_i32(state_i);
        self.anim_once = anim_once != 0;
        self.anim_use_track = anim_use_track != 0;
        self.ext_anim_started = ext_anim_started != 0;
        self.anim = 0;

        let num_nodes = env.web_path.nodes.len();
        self.node = if node_i >= 0 && (node_i as usize) < num_nodes {
            Some(node_i as usize)
        } else {
            None
        };
        self.last_node = if last_node_i >= 0 && (last_node_i as usize) < num_nodes {
            Some(last_node_i as usize)
        } else {
            None
        };

        self.enemy_timer.reset(enemy_period);
        self.enemy_timer.tick(enemy_time);
        self.ground_timer.reset(200);
        self.ground_timer.tick(199);
        self.ground_normal = ground_normal;
        self.blood_timer.reset(2000);
        self.blood_timer.tick(blood_time);
        self.blood_drops = blood_drops;
        self.looks_for_enemy = looks_for_enemy != 0;

        if self.state == DogState::Death {
            if let Some(frm) = self.frame.as_mut() {
                frm.tick(0);
                frm.update();
            }
            env.death_anim_replayed = true;
            self.death(env);
        } else {
            self.set_anim(anim_time);
        }
        if matches!(self.state, DogState::Chase | DogState::Bite) {
            self.enemy_id = env.player.as_ref().map(|p| p.actor_id);
        }
        self.update_path(self.goal, env);
        self.update(2, env);
        true
    }

    /// `C_dog::Collision` (`0x00438e20`, RVA `0x38e20`, `C_dog.cpp:1539`).
    pub fn collision(&mut self, ev: &CollisionEvent, env: &mut DogEnv) -> bool {
        if ev.actor_type != ACTOR_CAR && ev.actor_type != ACTOR_RAILWAY {
            return false;
        }
        self.energy -= 100.0;
        if self.energy > 0.0 {
            self.choose_action(DogState::Hit, 0, env);
        } else {
            self.choose_action(DogState::Death, 0, env);
        }
        self.set_anim(0.0);
        if let Some(s) = self.sounds[3].as_mut() {
            if !s.playing {
                s.playing = true;
                s.play_count = s.play_count.saturating_add(1);
            }
        }
        true
    }

    /// `C_dog::cbCollTester` (`0x00438eb0`, RVA `0x38eb0`, `C_dog.cpp:1559`).
    pub fn cb_coll_tester(&mut self, _obj: Option<&DynamicCollObject>) {
        if self.track_steps == 0 {
            self.track_steps = 10;
            self.track_steps_max = 10;
        } else {
            self.bloody_paws = true;
            self.track_steps_max = self.track_steps;
        }
    }

    // ---- Internal C_dog helpers (exact VC6 logic) ----

    fn set_anim(&mut self, start: f32) {
        if self.anim == self.next_anim {
            return;
        }
        let name = match self.next_anim {
            DOGANIM_BREATH => Some("Dbreath.i3d"),
            DOGANIM_RUN => Some("Drun.i3d"),
            DOGANIM_WALK => Some("Dwalk.i3d"),
            DOGANIM_SIT => Some("Dsit.i3d"),
            DOGANIM_SITTING => Some("Dsitting.i3d"),
            DOGANIM_BARK1 => Some("Dbark1.i3d"),
            DOGANIM_STAND => Some("Dstand.i3d"),
            DOGANIM_HIT => Some("Dhit.I3D"),
            DOGANIM_DEATH => Some("Ddeath.I3D"),
            DOGANIM_TURN_L => Some("DturnL.I3D"),
            DOGANIM_TURN_R => Some("DturnR.I3D"),
            DOGANIM_ATTACK => Some("Datack.I3D"),
            DOGANIM_DRB => Some("Ddrb.I3D"),
            _ => None,
        };
        if let Some(n) = name {
            self.anim_machine
                .set_anim(n, self.anim_once, start, self.anim_use_track);
        }
        self.anim = self.next_anim;
    }

    fn init_sounds(&mut self, env: &DogEnv) {
        for i in 0..DOG_NUM_SOUNDS {
            self.init_sound(i, env);
        }
    }

    fn init_sound(&mut self, i: usize, env: &DogEnv) {
        if i >= DOG_NUM_SOUNDS {
            return;
        }
        if env.sound_construct_ok {
            self.sounds[i] = Some(DogSoundSlot {
                constructed: true,
                sound_id: self.sound_ids[i],
                playing: false,
                looping: false,
                linked: true,
                play_count: self.sounds[i].as_ref().map_or(0, |s| s.play_count),
            });
        } else {
            self.sounds[i] = None;
        }
    }

    fn release_sounds(&mut self) {
        for slot in &mut self.sounds {
            *slot = None;
        }
    }

    fn get_sound_mut(&mut self, i: usize, env: &DogEnv) -> Option<&mut DogSoundSlot> {
        if i >= DOG_NUM_SOUNDS {
            return None;
        }
        if self.sounds[i].is_none() {
            self.init_sound(i, env);
        }
        self.sounds[i].as_mut()
    }

    fn get_sound_not_playing(&mut self, i: usize, env: &DogEnv) -> bool {
        self.get_sound_mut(i, env).is_some_and(|s| !s.playing)
    }

    fn stop_sound(&mut self, i: usize) {
        if i < DOG_NUM_SOUNDS {
            if let Some(s) = self.sounds[i].as_mut() {
                s.playing = false;
            }
        }
    }

    fn death(&mut self, env: &mut DogEnv) {
        for slot in &mut self.colls {
            if slot.take().is_some() {
                env.dyn_erased = env.dyn_erased.saturating_add(1);
            }
        }
        let body_name = self
            .frame
            .as_ref()
            .and_then(|f| f.find_child("body"))
            .map(|c| c.name.clone());
        env.lightness_deleted.push(body_name);
    }

    fn lose_head(&mut self, hit_dir: Vec3, env: &mut DogEnv) {
        let mut head_pos = self.base.pos;
        let mut head_dir = self.base.dir;
        if let Some(frm) = self.frame.as_mut() {
            if let Some(f) = frm.find_child_mut("f") {
                f.scale = Vec3::new(0.01, 0.01, 0.01);
                f.update();
                head_pos = f.world_pos();
                head_dir = f.dir();
            }
        }
        env.dropped_heads.push(DroppedDogHead {
            model_file: "hlavapsa.I3D".to_string(),
            pos: head_pos,
            dir: head_dir,
            weight: 5.0,
            friction: 0.45,
            velocity: hit_dir * 5.0,
            item_id: GAMEITEM_DOG_HEAD,
        });
    }

    fn ground(&mut self, time: u32, env: &DogEnv) {
        if self.state == DogState::Death {
            return;
        }
        if !self.ground_timer.tick(time) {
            return;
        }
        if let Some((hit_pos, hit_normal)) = env.line_v_hit {
            self.base.pos = hit_pos;
            self.ground_normal = hit_normal;
        }
        self.ground_timer.reset(200);
    }

    fn blood_step(&mut self, note: u32, env: &mut DogEnv) {
        let foot_name = match note {
            DOG_NOTE_STEP_1 => "v",
            DOG_NOTE_STEP_2 => "p",
            DOG_NOTE_STEP_4 => "n",
            DOG_NOTE_STEP_5 => "j",
            _ => return,
        };
        self.track_steps = self.track_steps.saturating_sub(1);
        if self.track_steps == 0 {
            self.bloody_paws = false;
        }
        let Some(frm) = self.frame.as_ref() else {
            return;
        };
        let Some(foot) = frm.find_child(foot_name) else {
            return;
        };
        let fp = foot.world_pos();
        let track_pos = Vec3::new(fp.x, fp.y + 0.3, fp.z);
        let dir = frm.dir();
        let mut alpha = if self.track_steps_max > 0 {
            f32::from(self.track_steps.saturating_add(2)) / f32::from(self.track_steps_max)
        } else {
            1.0
        };
        if alpha > 1.0 {
            alpha = 1.0;
        }
        env.track_effects.push(TrackEffectRequest {
            pos: track_pos,
            normal: Vec3::new(0.0, -1.0, 0.0),
            dir,
            size: Vec3::new(0.05, 0.05, 0.5),
            texture: TRACK_TEXTURE_PAW,
            alpha,
        });
    }

    fn is_blocked(&self, to: u32, env: &DogEnv) -> bool {
        let Some(from_idx) = self.node else {
            return false;
        };
        let from = from_idx as u32;
        for bc in &self.blocked_cons {
            if bc.time > env.game_time
                && ((bc.node == to && bc.blocked_node == from)
                    || (bc.node == from && bc.blocked_node == to))
            {
                return true;
            }
        }
        false
    }

    fn choose_next_checkpoint(&mut self, second: bool, env: &mut DogEnv) {
        let Some(cur_idx) = self.node else {
            return;
        };
        let Some(cur_node) = env.web_path.nodes.get(cur_idx).cloned() else {
            return;
        };
        let mut best: u16 = WEB_NONE;
        let mut next: u16 = WEB_NONE;
        let mut best_angle = f32::MAX;
        let mut next_angle = f32::MAX;
        for conn in &cur_node.conns {
            let to_idx = usize::from(conn.node);
            let Some(to_node) = env.web_path.nodes.get(to_idx) else {
                continue;
            };
            if (conn.flags & WEBF_ONEWAY) == 0
                && self.last_node != Some(to_idx)
                && (to_node.flags & WEBF_WALK_AREA) != 0
                && !self.is_blocked(u32::from(conn.node), env)
            {
                let angle = self.base.dir.angle_to(to_node.pos - self.base.pos);
                if best == WEB_NONE {
                    best = conn.node;
                    best_angle = angle;
                } else if angle < best_angle {
                    next = best;
                    best = conn.node;
                    next_angle = best_angle;
                    best_angle = angle;
                } else if next == WEB_NONE || angle < next_angle {
                    next = conn.node;
                    next_angle = angle;
                }
            }
        }
        if best == WEB_NONE {
            if let Some(prev) = self.last_node {
                self.last_node = self.node;
                self.node = Some(prev);
            }
        } else {
            self.last_node = self.node;
            if next == WEB_NONE || env.rnd_int(2) != 0 {
                self.node = Some(usize::from(best));
            } else {
                self.node = Some(usize::from(next));
            }
        }
        if let Some(idx) = self.node {
            if let Some(n) = env.web_path.nodes.get(idx) {
                let mut d = self.base.pos - n.pos;
                d.y = 0.0;
                if d.magnitude() < 0.01 {
                    if !second {
                        self.choose_next_checkpoint(true, env);
                    }
                } else {
                    self.update_path(n.pos, env);
                }
            }
        }
    }

    fn choose_action(&mut self, mut new_state: DogState, random: u8, env: &mut DogEnv) {
        if random != 0 {
            new_state = DogState::from_i32(env.rnd_int(i32::from(random)));
        }
        self.state = new_state;
        match new_state {
            DogState::NearestNode => {
                self.last_node = None;
                let near = env
                    .web_path
                    .get_near_node(self.base.pos, -1.0, WEB_NODES_ANY);
                if near >= 0 && (near as usize) < env.web_path.nodes.len() {
                    self.node = Some(near as usize);
                }
                self.choose_action(DogState::Random, 2, env);
            }
            DogState::Idle => {
                self.next_anim = DOGANIM_BREATH;
                self.anim_once = false;
                self.anim_use_track = false;
                self.idle_timer.reset(300);
            }
            DogState::Run => {
                self.choose_next_checkpoint(false, env);
                self.next_anim = DOGANIM_RUN;
                self.anim_once = false;
                self.anim_use_track = false;
            }
            DogState::Walk => {
                self.choose_next_checkpoint(false, env);
                self.next_anim = DOGANIM_WALK;
                self.anim_once = false;
                self.anim_use_track = false;
            }
            DogState::Sit => {
                self.next_anim = DOGANIM_SIT;
                self.anim_once = true;
                self.anim_use_track = false;
            }
            DogState::Bark => {
                self.next_anim = DOGANIM_BARK1;
                self.anim_once = true;
                self.anim_use_track = false;
            }
            DogState::Wait => {
                self.next_anim = DOGANIM_BREATH;
                self.anim_once = false;
                self.anim_use_track = true;
                let p = (env.rnd_int(1000) + 1000) as u32;
                self.wait_timer.reset(p);
            }
            DogState::Hit => {
                self.stop_sound(1);
                self.stop_sound(2);
                self.stop_sound(4);
                self.stop_sound(0);
                self.next_anim = DOGANIM_HIT;
                self.anim_once = false;
                self.anim_use_track = false;
            }
            DogState::Death => {
                self.next_anim = DOGANIM_DEATH;
                self.anim_once = true;
                self.anim_use_track = true;
                self.stop_sound(1);
                self.stop_sound(2);
                self.stop_sound(4);
                self.stop_sound(0);
                if env.game_effects > OPTION_MEDIUM {
                    let world_pos = self
                        .frame
                        .as_ref()
                        .map_or(self.base.pos, SimpleFrame::world_pos);
                    env.blood_drops.push(BloodDropRequest {
                        pos: world_pos + Vec3::new(0.0, 0.5, 0.0),
                        dir: Vec3::new(0.0, -1.0, 0.01),
                        scale: 0.45,
                        kind: 7,
                        pool: true,
                    });
                }
            }
            DogState::Chase => {
                self.anim_once = false;
                self.next_anim = DOGANIM_BREATH;
                self.anim_use_track = false;
            }
            DogState::Search => {
                if let Some(ref p) = env.player {
                    self.goal = p.pos;
                }
                self.enemy_id = None;
                self.anim_once = false;
                self.anim_use_track = false;
                self.next_anim = DOGANIM_BREATH;
                self.update_path(self.goal, env);
            }
            DogState::Stand => {
                self.state = DogState::Stand;
                self.next_anim = DOGANIM_STAND;
                self.anim_once = true;
                self.anim_use_track = false;
            }
            DogState::SitBark => {
                if env.rnd_int(2) != 0 {
                    self.ext_anim = Some("Dbark3.I3D".to_string());
                    self.anim_timer.reset(env.ext_anim_end_time);
                    self.state = DogState::SitBark;
                    self.next_anim = DOGANIM_SITTING;
                    self.anim_once = false;
                    self.anim_use_track = false;
                } else {
                    self.state = DogState::Drb;
                    self.next_anim = DOGANIM_DRB;
                    self.anim_once = true;
                    self.anim_use_track = false;
                }
            }
            DogState::Random
            | DogState::Bite
            | DogState::FaceEnemy
            | DogState::State11
            | DogState::Drb => {}
        }
    }

    fn ai_turn(&mut self, time: u32, target: Vec3) -> bool {
        let mut facing = true;
        let mut to_target = target - self.base.pos;
        to_target.y = 0.0;
        let mut cur = self.move_dir;
        cur.y = 0.0;
        let angle = angle_to_2(Vec2::new(to_target.x, to_target.z), Vec2::new(cur.x, cur.z));
        let limit = 20.0 * PI / 180.0;
        if angle > limit || angle < -limit {
            facing = false;
        }
        let step = (if angle > 0.0 { -4.0 } else { 4.0 }) * (time as f32 * 0.001);
        if step.abs() > angle.abs() {
            self.move_dir = to_target.normalized();
            return true;
        }
        rotate_dir(&mut cur, step);
        self.move_dir = cur.normalized();
        facing
    }

    fn test_collision(&self, mv: &mut Vec3, env: &DogEnv) -> bool {
        let mut d = *mv;
        d.y = 0.0;
        d.normalize();
        let from = self.base.pos + d * 0.3 + Vec3::new(0.0, 0.55, 0.0);
        if let Some((hit, normal)) = env.sphere_b_hit {
            *mv = hit - from;
            if mv.magnitude_sq() < 0.0001 {
                *mv = normal * 0.02;
            }
            return true;
        }
        false
    }

    fn ai_walk_run(&mut self, time: u32, target: Vec3, env: &DogEnv) -> bool {
        if !self.ai_turn(time, target) {
            return false;
        }
        self.next_anim = if self.state == DogState::Walk {
            DOGANIM_WALK
        } else {
            DOGANIM_RUN
        };
        self.anim_once = false;
        self.anim_use_track = false;
        let mut to_target = target - self.base.pos;
        let flat = Vec3::new(to_target.x, 0.0, to_target.z);
        let step = (time as f32 * 0.001) * self.speed;
        if step + 0.3 >= flat.magnitude() {
            self.base.pos += flat;
            return true;
        }
        to_target.y = 0.0;
        to_target.normalize();
        to_target *= step;
        if self.test_collision(&mut to_target, env) {
            if let Some(p) = self.path.as_mut() {
                let res = p.spec_result;
                if res == AIPATH_SPECIAL {
                    p.get_next_spec_waypoint();
                } else if res != AIPATH_NORMAL {
                    return true;
                }
            }
        }
        self.base.pos += to_target;
        let max_spd = if self.state == DogState::Walk {
            self.walk_speed
        } else {
            self.run_speed
        };
        if self.speed < max_spd {
            self.speed += time as f32 * self.acceleration * 0.001;
        }
        if self.speed > max_spd {
            self.speed = max_spd;
        }
        false
    }

    fn solve_path(&mut self, time: u32, env: &mut DogEnv) -> i32 {
        let Some(p_state) = self.path.as_ref().map(|p| p.state) else {
            return 2;
        };
        match p_state {
            AIPATH_NORMAL => {
                // Closed door at special point blocks previous->current web connection for 3s.
                let closed_door_edge = self.path.as_ref().and_then(|p| {
                    let sp = p.special.as_ref()?;
                    if !sp.door_open && p.node_index > 0 {
                        let from = p.nodes.get(p.node_index - 1)?.web_node;
                        let to = p.nodes.get(p.node_index)?.web_node;
                        if from != -1 {
                            return Some((from as usize, to));
                        }
                    }
                    None
                });
                if let Some((from, to)) = closed_door_edge {
                    if let Some(wn) = env.web_path.nodes.get(from) {
                        for (i, conn) in wn.conns.iter().enumerate() {
                            if i32::from(conn.node) == to {
                                self.blocked_cons.push(DogBlockedCon {
                                    node: from as u32,
                                    blocked_node: to as u32,
                                    conn: i as u32,
                                    time: env.game_time.saturating_add(3000),
                                });
                            }
                        }
                    }
                    return if self.unblock_path(env) { 1 } else { 2 };
                }

                let (need_walk, target) = match self.path.as_ref() {
                    Some(p) => {
                        let close =
                            (self.base.pos - p.target).magnitude_sq() < p.reach_sq;
                        (p.is_last_normal_waypoint() || !close, p.target)
                    }
                    None => return 2,
                };
                if need_walk && !self.ai_walk_run(time, target, env) {
                    return 0;
                }
                if let Some(p) = self.path.as_mut() {
                    p.get_next_normal_waypoint();
                    match p.state {
                        AIPATH_END => return 1,
                        AIPATH_NORMAL => {
                            let res = p.spec_after_advance;
                            if res == AIPATH_SPECIAL {
                                p.get_next_spec_waypoint();
                            } else if res == AIPATH_BLOCKED {
                                return 2;
                            }
                            return 0;
                        }
                        AIPATH_BLOCKED => {
                            let b = p.blocked;
                            self.blocked_cons.push(b);
                            return if self.unblock_path(env) { 1 } else { 2 };
                        }
                        _ => return 0,
                    }
                }
                0
            }
            AIPATH_SPECIAL => {
                let target = self.path.as_ref().map_or(Vec3::ZERO, |p| p.target);
                if !self.ai_walk_run(time, target, env) {
                    return 0;
                }
                let blocked_opt = if let Some(p) = self.path.as_mut() {
                    p.get_next_spec_waypoint();
                    if p.state != AIPATH_END {
                        return 0;
                    }
                    match p.spec_after_advance {
                        AIPATH_NORMAL => {
                            p.get_normal_waypoint();
                            return 0;
                        }
                        AIPATH_SPECIAL => {
                            p.get_next_spec_waypoint();
                            return 2;
                        }
                        AIPATH_BLOCKED => Some(p.blocked),
                        _ => return 0,
                    }
                } else {
                    None
                };
                if let Some(b) = blocked_opt {
                    self.blocked_cons.push(b);
                    return if self.unblock_path(env) { 1 } else { 2 };
                }
                0
            }
            AIPATH_BLOCKED => {
                if let Some(b) = self.path.as_ref().map(|p| p.blocked) {
                    self.blocked_cons.push(b);
                }
                if self.unblock_path(env) { 1 } else { 2 }
            }
            AIPATH_END => 1,
            _ => 0,
        }
    }

    fn return_from_attack_ai(&mut self, env: &mut DogEnv) {
        if self.anim_machine.ext_on {
            self.anim_machine.del_extended_anim();
        }
        self.enemy_id = None;
        let near = env
            .web_path
            .get_near_node(self.base.pos, -1.0, WEB_NODES_ANY);
        if near >= 0 && (near as usize) < env.web_path.nodes.len() {
            self.node = Some(near as usize);
        }
        self.choose_action(DogState::Random, 4, env);
    }

    fn test_enemy(&mut self, env: &mut DogEnv) -> bool {
        self.enemy_timer.reset(2000);
        if let Some(player) = env.player.clone() {
            if !player.in_car && !player.dead {
                let from = self.base.pos + self.base.dir * 0.5 + Vec3::new(0.0, 0.55, 0.0);
                let d = from - player.pos + Vec3::new(0.0, 1.5, 0.0);
                let dist = d.magnitude();
                if dist < 5.0 {
                    self.enemy_id = Some(player.actor_id);
                    if self.update_path(player.pos, env) {
                        if self.anim_machine.ext_on {
                            self.anim_machine.del_extended_anim();
                        }
                        self.choose_action(DogState::Chase, 0, env);
                        return true;
                    }
                }
                if dist < self.attack_range {
                    if env.line_h_blocked {
                        if self.enemy_id.is_some() {
                            self.choose_action(DogState::Search, 0, env);
                            return true;
                        }
                    } else {
                        self.enemy_id = Some(player.actor_id);
                        if self.update_path(player.pos, env) {
                            self.choose_action(DogState::Chase, 0, env);
                            return true;
                        }
                    }
                }
            }
        }
        self.return_from_attack_ai(env);
        false
    }

    fn unblock_path(&mut self, env: &DogEnv) -> bool {
        self.path = None;
        if !env.path_succeeds {
            return false;
        }
        let mut p = env.custom_path.clone().unwrap_or_else(|| DogAiPath {
            state: AIPATH_NORMAL,
            nodes: vec![
                DogPathNode {
                    pos: self.base.pos,
                    web_node: self.node.map_or(-1, |n| n as i32),
                },
                DogPathNode {
                    pos: self.goal,
                    web_node: -1,
                },
            ],
            node_index: 0,
            target: self.goal,
            ..DogAiPath::default()
        });
        p.get_next_normal_waypoint();
        let res = p.spec_result;
        if res == AIPATH_SPECIAL {
            p.get_next_spec_waypoint();
        } else if res == AIPATH_BLOCKED {
            self.path = Some(p);
            return false;
        }
        if let Some(n) = p.nodes.get(p.node_index) {
            if n.web_node >= 0 && (n.web_node as usize) < env.web_path.nodes.len() {
                self.last_node = self.node;
                self.node = Some(n.web_node as usize);
            }
        }
        self.path = Some(p);
        true
    }

    fn update_path(&mut self, new_goal: Vec3, env: &DogEnv) -> bool {
        self.goal = new_goal;
        self.path = None;
        if !env.path_succeeds {
            return false;
        }
        let mut p = env.custom_path.clone().unwrap_or_else(|| DogAiPath {
            state: AIPATH_NORMAL,
            nodes: vec![
                DogPathNode {
                    pos: self.base.pos,
                    web_node: self.node.map_or(-1, |n| n as i32),
                },
                DogPathNode {
                    pos: new_goal,
                    web_node: -1,
                },
            ],
            node_index: 0,
            target: new_goal,
            ..DogAiPath::default()
        });
        p.get_next_normal_waypoint();
        let res = p.spec_result;
        if res == AIPATH_SPECIAL {
            p.get_next_spec_waypoint();
            self.path = Some(p);
            return true;
        }
        let ok = res != AIPATH_BLOCKED;
        self.path = Some(p);
        ok
    }
}

/// `dog_notify_callback` (`0x00437dd0`, RVA `0x37dd0`, `C_dog.cpp:1093`).
///
/// Animation note callback registered on the dog's `"notify"` child frame (`CBM_ANIMNOTE`).
pub fn dog_notify_callback(
    notify_frame: Option<&SimpleFrame>,
    dog: Option<&mut DogActor>,
    _message: u32,
    param1: u32,
    _param2: u32,
    env: &mut DogEnv,
) -> u32 {
    if notify_frame.is_none() {
        return 0;
    }
    let Some(dog) = dog else {
        return 0;
    };
    if dog.base.actor_type != ACTOR_DOG {
        return 0;
    }
    let dog_world = dog
        .frame
        .as_ref()
        .map_or(dog.base.pos, SimpleFrame::world_pos);
    let d = env.camera_world_pos - dog_world;
    if d.x * d.x + d.y * d.y + d.z * d.z < 350.0 {
        match param1 {
            DOG_NOTE_STEP_1 | DOG_NOTE_STEP_2 | DOG_NOTE_STEP_4 | DOG_NOTE_STEP_5 => {
                let want_sound = (dog.base.act_flags == 0
                    || dog.base.act_flags == ACTF_CUTSCENE_PLAYED)
                    && env.game_effects > OPTION_LOW;
                if env.game_effects > OPTION_MEDIUM && dog.is_bloody_paws() {
                    dog.blood_step(param1, env);
                }
                if want_sound {
                    if let Some(s) = dog.get_sound_mut(0, env) {
                        if !s.playing {
                            s.playing = true;
                            s.play_count = s.play_count.saturating_add(1);
                        }
                    }
                }
            }
            DOG_NOTE_BARK => {
                if dog.get_sound_not_playing(2, env) {
                    dog.init_sound(2, env);
                    if let Some(s) = dog.get_sound_mut(2, env) {
                        s.looping = false;
                        s.playing = true;
                        s.play_count = s.play_count.saturating_add(1);
                    }
                }
            }
            _ => {}
        }
    }
    0
}

// ============================================================================
// Section 2: C_dyn_object (`game/actors/C_dyn_object.cpp`, 13 functions)
// ============================================================================

/// Cutscene keyframe matching `S_dyn_object_record` (`C_dyn_object.h:8-15`, 0x28 bytes).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct DynObjectRecord {
    pub time: i32,
    pub rec_type: i32,
    pub pos: Vec3,
    pub rot: Quat,
}

/// Recording/playback track matching `C_cutscene_records` usage in `C_dyn_object.cpp`.
#[derive(Debug, Clone, PartialEq)]
pub struct DynRecordTrack {
    pub records: Vec<DynObjectRecord>,
    pub cur_idx: Option<usize>,
    pub next_idx: Option<usize>,
    pub last_key_time: i32,
}

impl Default for DynRecordTrack {
    fn default() -> Self {
        Self {
            records: Vec::new(),
            cur_idx: None,
            next_idx: None,
            last_key_time: RECORDS_NO_KEY,
        }
    }
}

impl DynRecordTrack {
    pub fn get_cur(&self) -> Option<&DynObjectRecord> {
        self.cur_idx.and_then(|i| self.records.get(i))
    }

    pub fn get_next(&self) -> Option<&DynObjectRecord> {
        self.next_idx.and_then(|i| self.records.get(i))
    }

    pub fn push_record(&mut self, rec: DynObjectRecord) {
        let idx = self.records.len();
        self.records.push(rec);
        self.cur_idx = Some(idx);
        self.next_idx = Some(idx);
        self.last_key_time = rec.time;
    }
}

/// Rigid-body pose matching `S_dyn_pose` (`C_dyn_object.h:19-23`).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct DynPose {
    pub pos: Vec3,
    pub matrix: Mat4,
}

/// Rigid-body integration state matching `S_dyn_part` (`C_dyn_object.h:28-37`).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct DynPart {
    pub pose: DynPose,
    pub velocity: Vec3,
    pub rot_velocity: Vec3,
    pub force: Vec3,
    pub torque: Vec3,
    pub inv_matrix: Mat4,
    pub rot_velocity_local: Vec3,
}

/// Contact plane returned by `TestSphereSlide` (`S_slide_contact`).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct DynSlideContact {
    pub plane: Plane,
    pub pos: Vec3,
    pub owner_id: Option<u32>,
    pub owner_type: i32,
}

/// Ground hit returned by `TestLineV` inside `C_dyn_object::AI`.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct DynGroundHit {
    pub pos: Vec3,
    pub normal: Vec3,
    pub flags: u32,
    pub owner_id: Option<u32>,
    pub owner_type: i32,
}

/// Peer dynamic body state stored in `DynEnv` for `WakeTouching`, `ContactDyn`, `BoxesOverlap`,
/// and `support->touching` without aliasing `&mut DynObjectActor`.
#[derive(Debug, Clone, PartialEq)]
pub struct DynPeerBody {
    pub id: u32,
    pub actor_type: i32,
    pub pose_pos: Vec3,
    pub velocity: Vec3,
    pub rot_velocity_local: Vec3,
    pub inv_matrix: Mat4,
    pub inv_mass: f32,
    pub half_size: Vec3,
    pub frame_matrix: Mat4,
    pub awake: bool,
    pub woke: bool,
    pub act_state: i32,
    pub touching: Vec<u32>,
}

impl Default for DynPeerBody {
    fn default() -> Self {
        Self {
            id: 0,
            actor_type: ACTOR_DYN_OBJECT,
            pose_pos: Vec3::ZERO,
            velocity: Vec3::ZERO,
            rot_velocity_local: Vec3::ZERO,
            inv_matrix: Mat4::IDENTITY,
            inv_mass: 0.1,
            half_size: Vec3::new(0.5, 0.5, 0.5),
            frame_matrix: Mat4::IDENTITY,
            awake: false,
            woke: false,
            act_state: ACTSTATE_INACTIVE,
            touching: Vec::new(),
        }
    }
}

/// Cutscene registration record matching `C_recorder::AddActor`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DynCutsceneRegistration {
    pub actor_id: u32,
    pub size0: usize,
    pub size1: usize,
    pub size2: usize,
}

/// Outbound collision notification sent from `C_dyn_object` to another actor.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DynOutboundCollision {
    pub target_id: u32,
    pub point: Vec3,
    pub impulse_or_vel: Vec3,
    pub normal: Vec3,
    pub mass: f32,
}

/// Host world environment for `DynObjectActor`.
#[derive(Debug, Clone, Default)]
pub struct DynEnv {
    pub last_actor_number: i32,
    pub cutscene_scaled_time: i32,
    pub cutscene_registrations: Vec<DynCutsceneRegistration>,
    pub slide_contacts: Vec<DynSlideContact>,
    pub ground_hit: Option<DynGroundHit>,
    pub peers: BTreeMap<u32, DynPeerBody>,
    pub dyn_inserted: Vec<DynamicCollObject>,
    pub dyn_erased: usize,
    pub dyn_updated: usize,
    pub outbound_collisions: Vec<DynOutboundCollision>,
    pub scene_sector_updates: u32,
    pub act_state_changed: bool,
}

/// Contact-ring entry storing plane normal, signed plane offset (`ring_time`), and owning actor.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct DynRingContact {
    pub normal: Vec3,
    pub plane_d: f32,
    pub actor_id: Option<u32>,
    pub actor_type: i32,
}

/// Faithful pure-std behavioral model of `C_dyn_object` (`game/actors/C_dyn_object.h`, `.cpp`).
#[derive(Debug, Clone)]
pub struct DynObjectActor {
    pub base: ActorBase,
    pub frame: Option<SimpleFrame>,
    pub half_size: Vec3,
    pub hit_state: i32,
    pub cur_part: usize,
    pub next_part: usize,
    pub corners: [Vec3; DYN_NUM_CORNERS],
    pub touching: Vec<u32>,
    pub unknown_100: bool,
    pub sleep_delay: i32,
    pub tick: i32,
    pub contact_index: i32,
    pub inv_mass: f32,
    pub mass: f32,
    pub inv_inertia: Vec3,
    pub inertia: Vec3,
    pub parts: [DynPart; DYN_NUM_PARTS],
    pub linear_drag: f32,
    pub angular_drag: f32,
    pub force_sum: Vec3,
    pub torque_sum: Vec3,
    pub in_contact: bool,
    pub last_collider_frame: Option<u32>,
    pub step_count: i32,
    pub ring: [DynRingContact; DYN_NUM_RING],
    pub ring_start: usize,
    pub ring_count: usize,
    pub prev_world_corners: [Vec3; DYN_NUM_CORNERS],
    pub world_corners: [Vec3; DYN_NUM_CORNERS],
    pub hit_contact: [usize; DYN_MAX_HITS],
    pub hit_pos: [Vec3; DYN_MAX_HITS],
    pub num_hits: usize,
    pub hit_time: f32,
    pub support_points: [Vec3; DYN_NUM_RING],
    pub num_support_points: usize,
    pub awake: bool,
    pub woke: bool,
    pub matrix: Mat4,
    pub inv_matrix: Mat4,
    pub coll: DynamicCollObject,
    pub coll_frame: Option<SimpleFrame>,
    pub density: f32,
    pub friction: f32,
    pub side_friction: f32,
    pub restitution: f32,
    pub is_cylinder: bool,
    pub radius: f32,
    pub records: DynRecordTrack,
    // File-level statics from C_dyn_object.cpp (`push_offset`, `hits_*`)
    pub push_offset: Vec3,
    hits_n: usize,
    hits_ring_indices: [usize; DYN_MAX_HIT_LIST],
    hits_corner_idx: [usize; DYN_MAX_HIT_LIST],
}

impl Default for DynObjectActor {
    fn default() -> Self {
        Self::new(1)
    }
}

impl DynObjectActor {
    /// Faithful `C_dyn_object::C_dyn_object` (`C_dyn_object.cpp:956`).
    pub fn new(id: u32) -> Self {
        Self {
            base: ActorBase::new(id, ACTOR_DYN_OBJECT),
            frame: None,
            half_size: Vec3::ZERO,
            hit_state: 2,
            cur_part: 0,
            next_part: 1,
            corners: [Vec3::ZERO; DYN_NUM_CORNERS],
            touching: Vec::new(),
            unknown_100: false,
            sleep_delay: 0,
            tick: 0,
            contact_index: -1,
            inv_mass: 0.0,
            mass: 0.0,
            inv_inertia: Vec3::ZERO,
            inertia: Vec3::ZERO,
            parts: [DynPart::default(); DYN_NUM_PARTS],
            linear_drag: 0.32,
            angular_drag: 0.5,
            force_sum: Vec3::ZERO,
            torque_sum: Vec3::ZERO,
            in_contact: false,
            last_collider_frame: None,
            step_count: 0,
            ring: [DynRingContact::default(); DYN_NUM_RING],
            ring_start: 0,
            ring_count: 0,
            prev_world_corners: [Vec3::ZERO; DYN_NUM_CORNERS],
            world_corners: [Vec3::ZERO; DYN_NUM_CORNERS],
            hit_contact: [0; DYN_MAX_HITS],
            hit_pos: [Vec3::ZERO; DYN_MAX_HITS],
            num_hits: 0,
            hit_time: -1.0,
            support_points: [Vec3::ZERO; DYN_NUM_RING],
            num_support_points: 0,
            awake: false,
            woke: false,
            matrix: Mat4::IDENTITY,
            inv_matrix: Mat4::IDENTITY,
            coll: DynamicCollObject::default(),
            coll_frame: None,
            density: 50.0,
            friction: 0.4,
            side_friction: 2.5,
            restitution: 0.6,
            is_cylinder: false,
            radius: 0.0,
            records: DynRecordTrack::default(),
            push_offset: Vec3::ZERO,
            hits_n: 0,
            hits_ring_indices: [0; DYN_MAX_HIT_LIST],
            hits_corner_idx: [0; DYN_MAX_HIT_LIST],
        }
    }

    /// `C_dyn_object::Collision` (`0x00414aa0`, RVA `0x14aa0`, `C_dyn_object.cpp:173`).
    pub fn collision(&mut self, ev: &CollisionEvent, env: &mut DynEnv) -> bool {
        match ev.actor_type {
            ACTOR_PLAYER | ACTOR_HUMAN | ACTOR_ENTITY => {
                self.last_collider_frame = ev.actor_frame_id;
                let dir = ev.v2.normalized();
                let mut speed = dir.dot(self.parts[self.cur_part].velocity);
                if speed > 5.0 {
                    speed = 5.0;
                }
                let mut hit = ev.v1;
                if !self.is_cylinder {
                    let center = self.parts[self.cur_part].pose.pos;
                    let (h, _n, _ok) = self.line_vs_box(center - dir * 10.0, center);
                    hit = h;
                }
                let mut force = self.mass * 25.0;
                if force < 5.0 {
                    force = 5.0;
                }
                force *= 5.0 - speed;
                if force > 100.0 {
                    force = 100.0;
                }
                self.add_force((hit - ev.v1) * 0.5 + ev.v1, dir * force, env);
                false
            }
            ACTOR_CAR | ACTOR_RAILWAY | ACTOR_DYN_OBJECT => {
                self.external_impuls(ev.v1, ev.v2, env);
                false
            }
            _ => false,
        }
    }

    /// `C_dyn_object::Hit` (`0x00414e00`, RVA `0x14e00`, `C_dyn_object.cpp:213`).
    pub fn hit(&mut self, ev: &HitEvent, env: &mut DynEnv) -> bool {
        match ev.hit_type {
            HIT_SHOT => {
                self.external_impuls(ev.v2, ev.v3 * (ev.damage * -0.1), env);
            }
            HIT_EXPLOSION => {
                let dir = ev.v1.normalized();
                self.external_impuls(ev.v2, dir * (ev.damage * -0.1), env);
                return true;
            }
            _ => {}
        }
        true
    }

    /// `C_dyn_object::Init` (`0x004189d0`, RVA `0x189d0`, `C_dyn_object.cpp:964`).
    pub fn init(&mut self, mut frm: Option<SimpleFrame>, env: &mut DynEnv) -> bool {
        let Some(ref mut f) = frm else {
            return false;
        };
        if !self.base.init_actor(f, &mut env.last_actor_number) {
            return false;
        }
        if f.frame_type != FRAME_MODEL {
            return false;
        }
        f.ref_count = f.ref_count.saturating_add(1);
        self.frame = frm;
        self.is_cylinder = false;
        self.cur_part = 0;
        self.next_part = 1;
        self.corners = [Vec3::ZERO; DYN_NUM_CORNERS];
        self.linear_drag = 0.32;
        self.angular_drag = 0.5;
        self.inv_mass = 0.0;
        self.mass = 0.0;
        self.inv_inertia = Vec3::ZERO;
        self.inertia = Vec3::ZERO;
        self.parts = [DynPart::default(); DYN_NUM_PARTS];
        self.density = 50.0;
        self.restitution = 0.6;
        self.friction = 0.4;
        self.side_friction = 2.5;
        self.in_contact = false;
        self.num_hits = 0;
        self.tick = 0;
        self.contact_index = -1;
        self.init_mass();
        true
    }

    /// `C_dyn_object::cbEnumColl` (`0x00418e60`, RVA `0x18e60`, `C_dyn_object.cpp:1087`).
    ///
    /// Builds the dynamic collision box (`dynB` = `DYNCOLL_OBB`, `dynA` = `DYNCOLL_DYNA`)
    /// or sphere (`dynS` = `DYNCOLL_DYNS`) from dummy frames whose property starts with `"dyn"`.
    pub fn cb_enum_coll(obj: &mut Self, frm: &SimpleFrame, env: &mut DynEnv) -> u32 {
        if frm.frame_type == FRAME_DUMMY {
            let bytes = frm.property.as_bytes();
            let is_dyn = bytes.len() >= 4
                && bytes[0].eq_ignore_ascii_case(&b'd')
                && bytes[1].eq_ignore_ascii_case(&b'y')
                && bytes[2].eq_ignore_ascii_case(&b'n');
            if is_dyn && frm.parent_id.is_some() {
                let obj_frame_id = obj.frame.as_ref().map(|f| f.id);
                match bytes[3] {
                    b'B' | b'b' | b'A' | b'a' => {
                        let coll_type = if matches!(bytes[3], b'B' | b'b') {
                            DYNCOLL_OBB
                        } else {
                            DYNCOLL_DYNA
                        };
                        let scale = frm.world_scale();
                        let mut m = frm.matrix;
                        if scale.x != 0.0 {
                            m.set_row(0, m.row(0) / scale.x);
                        }
                        if scale.y != 0.0 {
                            m.set_row(1, m.row(1) / scale.y);
                        }
                        if scale.z != 0.0 {
                            m.set_row(2, m.row(2) / scale.z);
                        }
                        let mut inv = m;
                        inv.invert();
                        obj.matrix = m;
                        obj.inv_matrix = inv;
                        obj.coll_frame = Some(frm.clone());
                        obj.coll = DynamicCollObject {
                            coll_type,
                            frame_id: obj_frame_id,
                            flags: DYNCOLLF_PHTHING,
                            bsphere: BSphere {
                                pos: frm.world_pos(),
                                radius: 1.0,
                            },
                            bbox: BBox {
                                min: frm.dummy_bbox.min.mul_comp(scale),
                                max: frm.dummy_bbox.max.mul_comp(scale),
                            },
                            matrix: obj.matrix,
                            inv_matrix: obj.inv_matrix,
                            owner_id: Some(obj.base.id),
                        };
                        env.dyn_inserted.push(obj.coll.clone());
                    }
                    b'S' | b's' => {
                        let scale = frm.world_scale();
                        let ext = (frm.dummy_bbox.max - frm.dummy_bbox.min).mul_comp(scale);
                        let radius = ext.x.max(ext.y).max(ext.z) * 0.5;
                        let m = frm.matrix;
                        let mut inv = m;
                        inv.invert();
                        obj.matrix = m;
                        obj.inv_matrix = inv;
                        obj.coll_frame = Some(frm.clone());
                        obj.coll = DynamicCollObject {
                            coll_type: DYNCOLL_DYNS,
                            frame_id: obj_frame_id,
                            flags: DYNCOLLF_PHTHING,
                            bsphere: BSphere {
                                pos: frm.world_pos(),
                                radius,
                            },
                            bbox: frm.dummy_bbox,
                            matrix: obj.matrix,
                            inv_matrix: obj.inv_matrix,
                            owner_id: Some(obj.base.id),
                        };
                        env.dyn_inserted.push(obj.coll.clone());
                    }
                    _ => {}
                }
            }
        }
        I3DENUMRET_OK
    }

    /// `C_dyn_object::GameInit` (`0x004195f0`, RVA `0x195f0`, `C_dyn_object.cpp:1196`).
    pub fn game_init(&mut self, env: &mut DynEnv) {
        self.base.game_init_actor(self.frame.as_mut());
        self.init_mass();
        if let Some(frm) = self.frame.as_mut() {
            frm.debustize();
        }
        self.radius = (self.half_size.x * self.half_size.x
            + self.half_size.y * self.half_size.y
            + self.half_size.z * self.half_size.z)
            .sqrt();
        let (mut m, pos, bb, dummies) = if let Some(frm) = self.frame.as_ref() {
            let mut dlist = Vec::new();
            Self::collect_dummies(frm, &mut dlist);
            (frm.matrix, frm.pos, frm.bvol.bbox, dlist)
        } else {
            (Mat4::IDENTITY, self.base.pos, BBox::default(), Vec::new())
        };
        m.set_row(3, Vec3::ZERO);
        Self::orthonormalize(&mut m);
        self.parts[self.cur_part].pose = DynPose { pos, matrix: m };
        self.parts[self.next_part].pose = DynPose { pos, matrix: m };
        for p in &mut self.parts {
            p.inv_matrix = Mat4::IDENTITY;
        }
        let cx = bb.min.x + (bb.max.x - bb.min.x) * 0.5;
        let cz = bb.min.z + (bb.max.z - bb.min.z) * 0.5;
        if self.is_cylinder {
            self.corners[0] = Vec3::new(cx, bb.min.y, cz);
            self.corners[1] = Vec3::new(cx, bb.max.y, cz);
        } else {
            self.corners = [
                Vec3::new(bb.min.x, bb.min.y, bb.min.z),
                Vec3::new(bb.max.x, bb.min.y, bb.min.z),
                Vec3::new(bb.max.x, bb.max.y, bb.min.z),
                Vec3::new(bb.min.x, bb.max.y, bb.min.z),
                Vec3::new(bb.min.x, bb.min.y, bb.max.z),
                Vec3::new(bb.max.x, bb.min.y, bb.max.z),
                Vec3::new(bb.max.x, bb.max.y, bb.max.z),
                Vec3::new(bb.min.x, bb.max.y, bb.max.z),
            ];
        }
        self.step_count = 0;
        self.woke = false;
        self.awake = false;
        self.touching.clear();
        self.unknown_100 = true;
        self.parts[self.cur_part].rot_velocity = Vec3::ZERO;
        self.parts[self.cur_part].velocity = Vec3::ZERO;
        self.parts[self.cur_part].rot_velocity_local = Vec3::ZERO;
        self.force_sum = Vec3::ZERO;
        self.torque_sum = Vec3::ZERO;
        self.sleep_delay = 0;
        self.coll = DynamicCollObject::default();
        self.coll_frame = None;
        for dummy in &dummies {
            Self::cb_enum_coll(self, dummy, env);
        }
        self.ring_start = 0;
        self.ring_count = 0;
    }

    /// `C_dyn_object::SaveData` (`0x00419b20`, RVA `0x19b20`, `C_dyn_object.cpp:1259`).
    ///
    /// Writes `i32` version (`0x11`) followed by the 20-byte block `[density..radius)`:
    /// `density`, `friction`, `side_friction`, `restitution`, `is_cylinder` + 3 padding bytes.
    pub fn save_data(&self, chunk: &mut ChunkBuffer) -> bool {
        chunk.write_i32(DYN_OBJECT_DATA_VERSION);
        chunk.write_f32(self.density);
        chunk.write_f32(self.friction);
        chunk.write_f32(self.side_friction);
        chunk.write_f32(self.restitution);
        chunk.write_bool(self.is_cylinder);
        chunk.write_bytes(&[0u8; 3]);
        true
    }

    /// `C_dyn_object::LoadData` (`0x00419b80`, RVA `0x19b80`, `C_dyn_object.cpp:1268`).
    pub fn load_data(&mut self, chunk: &mut ChunkBuffer) -> bool {
        let Some(version) = chunk.read_i32() else {
            return false;
        };
        if version != DYN_OBJECT_DATA_VERSION {
            return false;
        }
        let Some(density) = chunk.read_f32() else {
            return false;
        };
        let Some(friction) = chunk.read_f32() else {
            return false;
        };
        let Some(side_friction) = chunk.read_f32() else {
            return false;
        };
        let Some(restitution) = chunk.read_f32() else {
            return false;
        };
        let Some(is_cylinder) = chunk.read_bool() else {
            return false;
        };
        if chunk.read_fixed::<3>().is_none() {
            return false;
        }
        self.density = density;
        self.friction = friction;
        self.side_friction = side_friction;
        self.restitution = restitution;
        self.is_cylinder = is_cylinder;
        true
    }

    /// `C_dyn_object::AI` (`0x00419c70`, RVA `0x19c70`, `C_dyn_object.cpp:1291`).
    pub fn ai(&mut self, time: u32, env: &mut DynEnv) {
        if (self.base.act_flags & ACTF_CUTSCENE_PLAYED) != 0 {
            return;
        }
        if !self.awake {
            self.base
                .set_act_state(ACTSTATE_INACTIVE, &mut env.act_state_changed);
            if !self.awake {
                return;
            }
        }
        let mut tested = false;
        let mut passes: i32 = 1;
        let duration = (time as f64 * 0.001) as f32;
        let mut dt = duration;
        if duration > 0.06 {
            dt *= 0.5;
            passes = 2;
        }

        loop {
            let mut ground_ok = true;
            let mut t_cur = 0.0_f32;
            let mut t_end = dt;
            let mut need_forces = true;
            let mut support_id: Option<u32> = None;
            let mut steps: i32 = 0;
            let mut hit_any = false;
            let mut need_prev = true;

            while t_cur < t_end {
                steps += 1;
                let max_steps = if self.is_cylinder { 100 } else { 50 };
                if steps >= max_steps {
                    self.put_to_sleep(false, env);
                    break;
                }
                if need_forces {
                    self.calc_forces(self.cur_part);
                }
                for p in &mut self.parts {
                    Self::clamp_matrix(&mut p.pose.matrix);
                }
                let mut step = t_end - t_cur;
                self.integrate_step(step);
                self.in_contact = false;

                if !tested {
                    let mut slide_list: Vec<DynSlideContact> = Vec::new();
                    if self.tick == 0 || (self.tick + 1) % 2 == 0 {
                        self.ring_count = 0;
                        for sc in env.slide_contacts.iter().take(DYN_MAX_SLIDE) {
                            slide_list.push(*sc);
                        }
                    }
                    let keep_ground = self.tick % 2 != 0
                        && !(self.tick % 4 == 0
                            && self.contact_index >= 0
                            && (self.contact_index as usize) < DYN_NUM_RING
                            && self.ring[self.contact_index as usize].actor_id.is_some());
                    if keep_ground {
                        if self.contact_index >= 0
                            && (self.contact_index as usize) < DYN_NUM_RING
                            && self.ring_count == 0
                        {
                            let c = self.ring[self.contact_index as usize];
                            self.contact_index = self.add_contact(
                                c.normal,
                                c.plane_d,
                                c.actor_id,
                                c.actor_type,
                            );
                        }
                    } else {
                        if self.contact_index != -1 {
                            self.remove_contact(self.contact_index);
                            self.contact_index = -1;
                        }
                        if self.parts[self.cur_part].velocity.y <= 0.5 {
                            if let Some(hit) = env.ground_hit {
                                let d = -hit.pos.dot(hit.normal);
                                let p0 = self.parts[self.cur_part].pose.pos;
                                let p1 = self.parts[self.next_part].pose.pos;
                                if p0.dot(hit.normal) + d > self.radius + 0.2
                                    && p1.dot(hit.normal) + d > self.radius + 0.2
                                {
                                    ground_ok = false;
                                } else {
                                    let (act_id, act_type) =
                                        if (hit.flags & COLLHF_DYNAMIC) != 0 {
                                            (hit.owner_id, hit.owner_type)
                                        } else {
                                            (None, 0)
                                        };
                                    self.contact_index =
                                        self.add_contact(hit.normal, d, act_id, act_type);
                                }
                            }
                        }
                    }
                    let p0 = self.parts[self.cur_part].pose.pos;
                    let p1 = self.parts[self.next_part].pose.pos;
                    for sc in &slide_list {
                        if sc.owner_id == Some(self.base.id) {
                            continue;
                        }
                        let n = sc.plane.normal;
                        let sd = sc.plane.d;
                        if p0.dot(n) + sd <= 0.01 || p1.dot(n) + sd <= 0.01 {
                            self.add_contact(n, self.radius + sd, sc.owner_id, sc.owner_type);
                        }
                    }
                    self.tick += 1;
                }
                tested = true;

                let corner_count = if self.is_cylinder { 2 } else { DYN_NUM_CORNERS };
                if self.ring_count > 0 && need_forces && need_prev {
                    let m = self.frame_matrix();
                    for i in 0..corner_count {
                        self.prev_world_corners[i] = self.corners[i].transform_point(&m);
                    }
                }
                let next_pose = self.parts[self.next_part].pose;
                self.place_frame(next_pose);
                if self.ring_count > 0 {
                    let m = self.frame_matrix();
                    for i in 0..corner_count {
                        self.world_corners[i] = self.corners[i].transform_point(&m);
                    }
                }
                let cur_pose = self.parts[self.cur_part].pose;
                self.place_frame(cur_pose);
                self.find_contacts(self.next_part, env);
                let next_pose_2 = self.parts[self.next_part].pose;
                self.place_frame(next_pose_2);

                let mut stuck = false;
                let mut pushed_out = false;
                if self.hit_state == 3 {
                    pushed_out = true;
                } else {
                    let mut resolve_iters = 0usize;
                    while self.hit_state == 0 && resolve_iters < 64 {
                        resolve_iters += 1;
                        if step.abs() <= 1.0e-5 {
                            self.parts[self.cur_part].pose.pos.y += 0.001;
                            self.put_to_sleep(false, env);
                            stuck = true;
                            break;
                        }
                        t_end = step * self.hit_time + t_cur;
                        step = t_end - t_cur;
                        self.integrate_step(step);
                        let np = self.parts[self.next_part].pose;
                        self.place_frame(np);
                        let m = self.frame_matrix();
                        for i in 0..corner_count {
                            self.world_corners[i] = self.corners[i].transform_point(&m);
                        }
                        self.resolve_contacts(self.next_part);
                        if self.hit_state == 3 {
                            pushed_out = true;
                            break;
                        }
                    }
                }

                if stuck {
                    let cp = self.parts[self.cur_part].pose;
                    self.place_frame(cp);
                    break;
                }
                if pushed_out {
                    need_prev = true;
                    need_forces = true;
                    self.parts[self.cur_part].pose.pos -= self.push_offset;
                    let cp = self.parts[self.cur_part].pose;
                    self.place_frame(cp);
                    continue;
                }

                if self.hit_state == 1 {
                    let part_idx = self.next_part;
                    let part_pos = self.parts[part_idx].pose.pos;
                    let part_vel = self.parts[part_idx].velocity;
                    let part_rvel = self.parts[part_idx].rot_velocity_local;
                    let mut vels = Vec::with_capacity(self.num_hits);
                    for &hp in self.hit_pos.iter().take(self.num_hits) {
                        let rel = hp - part_pos;
                        vels.push(part_rvel.cross(rel) + part_vel);
                    }
                    for (hit_i, &vel) in vels.iter().enumerate() {
                        hit_any = true;
                        self.num_support_points = 0;
                        let idx = self.hit_contact[hit_i];
                        let rc = self.ring[idx];
                        let hp = self.hit_pos[hit_i];
                        let is_dynamic_contact = rc.actor_id.is_some()
                            && (rc.actor_type == ACTOR_CAR
                                || (rc.actor_type == ACTOR_DYN_OBJECT
                                    && idx as i32 != self.contact_index));
                        if is_dynamic_contact {
                            if let Some(other_id) = rc.actor_id {
                                if rc.actor_type == ACTOR_DYN_OBJECT {
                                    if self.contact_dyn(
                                        part_idx, rc.normal, hp, vel, other_id, env,
                                    ) {
                                        self.remove_contact(idx as i32);
                                        self.tick = 0;
                                    }
                                } else if self.contact_actor(
                                    part_idx, rc.normal, hp, vel, other_id, env,
                                ) {
                                    if idx as i32 == self.contact_index {
                                        self.contact_index = -1;
                                    }
                                    self.remove_contact(idx as i32);
                                    self.tick = 0;
                                }
                            }
                        } else {
                            if rc.actor_type == ACTOR_DYN_OBJECT {
                                support_id = rc.actor_id;
                            }
                            self.apply_contact(part_idx, rc.normal, hp, vel);
                            if self.num_support_points < DYN_NUM_RING {
                                self.support_points[self.num_support_points] = hp;
                                self.num_support_points += 1;
                            }
                            if let Some(other_id) = rc.actor_id {
                                if rc.actor_type != ACTOR_DYN_OBJECT
                                    && rc.actor_type != ACTOR_CAR
                                {
                                    env.outbound_collisions.push(DynOutboundCollision {
                                        target_id: other_id,
                                        point: hp,
                                        impulse_or_vel: vel,
                                        normal: rc.normal,
                                        mass: self.mass,
                                    });
                                }
                            }
                        }
                    }
                }

                t_cur = t_end;
                t_end = dt;
                if self.ring_count > 0 {
                    need_prev = false;
                    self.prev_world_corners[..corner_count]
                        .copy_from_slice(&self.world_corners[..corner_count]);
                }
                if passes >= 2 {
                    let d =
                        self.parts[self.next_part].pose.pos - self.parts[self.cur_part].pose.pos;
                    if d.magnitude() > 0.05 {
                        self.force_sum = Vec3::ZERO;
                        self.torque_sum = Vec3::ZERO;
                    }
                } else {
                    self.force_sum = Vec3::ZERO;
                    self.torque_sum = Vec3::ZERO;
                }
                self.cur_part = usize::from(self.cur_part == 0);
                self.next_part = usize::from(self.next_part == 0);
                need_forces = true;
                if hit_any {
                    self.in_contact = true;
                }
            }

            if !self.awake {
                return;
            }
            if self.sleep_delay > 0 {
                self.sleep_delay -= 1;
            }
            let mut should_sleep = false;
            let mut dead = false;
            if self.ring_count != 0
                && self.sleep_delay == 0
                && ground_ok
                && self.contact_index >= 0
                && (self.contact_index as usize) < DYN_NUM_RING
            {
                let ci = self.contact_index as usize;
                let axis = if self.is_cylinder {
                    self.frame_matrix().row(1)
                } else {
                    self.frame
                        .as_ref()
                        .map_or(Vec3::UNIT_Z, SimpleFrame::dir)
                };
                let angle = self.ring[ci].normal.angle_to(axis);
                if angle <= PI * 0.04
                    || angle >= PI * 0.96
                    || (angle - FRAC_PI_2).abs() <= PI * 0.04
                {
                    let cur = &self.parts[self.cur_part];
                    let speed = cur.velocity.magnitude();
                    let rot_speed = cur.rot_velocity_local.magnitude();
                    if cur.velocity.dot(self.ring[self.ring_start].normal) < 0.09
                        && rot_speed < 1.2
                        && speed < 0.7
                    {
                        let d = -self.ring[ci].normal.dot(cur.pose.pos);
                        if self.is_cylinder {
                            if (angle - FRAC_PI_2).abs() <= PI * 0.04 {
                                if Vec3::UNIT_Y.angle_to(self.ring[ci].normal) <= PI / 10.0
                                    && (self.ring[ci].plane_d - d).abs() < self.half_size.x + 0.1
                                {
                                    should_sleep = true;
                                }
                            } else if (self.ring[ci].plane_d - d).abs() < self.half_size.y + 0.1 {
                                should_sleep = true;
                            }
                        } else if (self.ring[ci].plane_d - d).abs() < self.radius + 0.1 {
                            should_sleep = true;
                        }
                    }
                }
            }
            if !should_sleep {
                if self.parts[self.cur_part].velocity.y < -25.0 {
                    dead = true;
                    should_sleep = true;
                } else {
                    passes -= 1;
                    if passes == 0 {
                        break;
                    }
                    continue;
                }
            }
            if should_sleep {
                self.put_to_sleep(dead, env);
                if let Some(sup_id) = support_id {
                    if let Some(peer) = env.peers.get_mut(&sup_id) {
                        if peer.touching.len() < DYN_MAX_TOUCHING {
                            peer.touching.push(self.base.id);
                        }
                    }
                }
                break;
            }
        }

        if let Some(frm) = self.frame.as_mut() {
            frm.update();
        }
        if let Some(cf) = self.coll_frame.as_ref() {
            self.coll.bsphere.pos = cf.world_pos();
            let mut m = cf.matrix;
            let sc = cf.world_scale();
            if sc.x != 0.0 {
                m.set_row(0, m.row(0) / sc.x);
            }
            if sc.y != 0.0 {
                m.set_row(1, m.row(1) / sc.y);
            }
            if sc.z != 0.0 {
                m.set_row(2, m.row(2) / sc.z);
            }
            self.matrix = m;
            self.inv_matrix = m;
            self.inv_matrix.invert();
            self.coll.matrix = self.matrix;
            self.coll.inv_matrix = self.inv_matrix;
            env.dyn_updated = env.dyn_updated.saturating_add(1);
        }
    }

    /// `C_dyn_object::AddToCutscene` (`0x0041b6b0`, RVA `0x1b6b0`, `C_dyn_object.cpp:1662`).
    pub fn add_to_cutscene(&self, env: &mut DynEnv) -> bool {
        env.cutscene_registrations.push(DynCutsceneRegistration {
            actor_id: self.base.id,
            size0: DYN_OBJECT_RECORD_SIZE,
            size1: DYN_OBJECT_RECORD_SIZE,
            size2: DYN_OBJECT_RECORD_TYPE2_SIZE,
        });
        true
    }

    /// `C_dyn_object::RecordKey` (`0x0041b6d0`, RVA `0x1b6d0`, `C_dyn_object.cpp:1672`).
    pub fn record_key(&mut self, time: i32) -> i32 {
        let mut add = false;
        let mut pos = self.frame.as_ref().map_or(self.base.pos, |f| f.pos);
        let mut rot = self.frame.as_ref().map_or(Quat::IDENTITY, |f| f.rot);
        let last = self.records.get_cur().copied();
        if let Some(last_rec) = last {
            if self.woke {
                if !self.awake || time - self.records.last_key_time >= 100 {
                    add = true;
                }
                self.woke = false;
                if self.awake {
                    pos = last_rec.pos;
                    rot = last_rec.rot;
                }
            } else {
                let dist = (last_rec.pos - pos).magnitude();
                if dist >= 0.7 {
                    add = true;
                } else {
                    if time - self.records.last_key_time < 200 {
                        return -1;
                    }
                    if dist >= 0.3 {
                        add = true;
                    }
                    let mut m = self.frame_matrix();
                    let scale = self.frame.as_ref().map_or(Vec3::ONE, |f| f.scale);
                    if scale != Vec3::ONE {
                        if scale.x != 0.0 {
                            m.set_row(0, m.row(0) / scale.x);
                        }
                        if scale.y != 0.0 {
                            m.set_row(1, m.row(1) / scale.y);
                        }
                        if scale.z != 0.0 {
                            m.set_row(2, m.row(2) / scale.z);
                        }
                    }
                    let rm = rot.rotation_matrix();
                    if m.row(0).angle_to(rm.row(0)) >= FRAC_PI_4
                        || m.row(1).angle_to(rm.row(1)) >= FRAC_PI_4
                        || m.row(2).angle_to(rm.row(2)) >= FRAC_PI_4
                    {
                        add = true;
                    }
                }
            }
        } else {
            add = true;
        }
        if add {
            self.records.push_record(DynObjectRecord {
                time,
                rec_type: 1,
                pos,
                rot,
            });
            1
        } else {
            -1
        }
    }

    /// `C_dyn_object::GetRecordPos` (`0x0041bae0`, RVA `0x1bae0`, `C_dyn_object.cpp:1754`).
    pub fn get_record_pos(&self, _time: i32) -> Vec3 {
        Vec3::ZERO
    }

    /// `C_dyn_object::GetRecordRot` (`0x0041bb00`, RVA `0x1bb00`, `C_dyn_object.cpp:1761`).
    pub fn get_record_rot(&self, _time: i32) -> Quat {
        Quat::ZERO
    }

    /// `C_dyn_object::PlayStep` (`0x00443ff0`, RVA `0x43ff0`, `C_dyn_object.cpp:1769`).
    pub fn play_step(&mut self, _time: i32, env: &mut DynEnv) {
        let Some(rec) = self.records.get_cur().copied() else {
            return;
        };
        let next = self.records.get_next().copied().unwrap_or(rec);
        let scaled_time = env.cutscene_scaled_time;
        let same_record = self.records.cur_idx == self.records.next_idx;
        let (pos, rot) = if scaled_time <= rec.time {
            (rec.pos, rec.rot)
        } else if !same_record && scaled_time <= next.time && next.time != rec.time {
            let f = (scaled_time - rec.time) as f64 / (next.time - rec.time) as f64;
            let p = rec.pos * (1.0 - f) as f32 + next.pos * f as f32;
            let r = rec.rot.slerp(next.rot, f as f32);
            (p, r)
        } else {
            (next.pos, next.rot)
        };
        if let Some(frm) = self.frame.as_mut() {
            frm.set_pos(pos);
            frm.set_rot(rot);
            frm.update();
            env.scene_sector_updates = env.scene_sector_updates.saturating_add(1);
        }
    }

    // ---- Supporting rigid-body physics helpers (exact C_dyn_object.cpp formulas) ----

    fn frame_matrix(&self) -> Mat4 {
        self.frame
            .as_ref()
            .map_or(Mat4::IDENTITY, |f| f.matrix)
    }

    fn collect_dummies(frm: &SimpleFrame, out: &mut Vec<SimpleFrame>) {
        if frm.frame_type == FRAME_DUMMY {
            out.push(frm.clone());
        }
        for child in &frm.children {
            Self::collect_dummies(child, out);
        }
    }

    fn put_to_sleep(&mut self, dead: bool, env: &mut DynEnv) {
        self.woke = true;
        let st = if dead { ACTSTATE_NONE } else { ACTSTATE_INACTIVE };
        self.base.set_act_state(st, &mut env.act_state_changed);
        self.awake = false;
        self.parts[self.cur_part].rot_velocity = Vec3::ZERO;
        self.parts[self.cur_part].velocity = Vec3::ZERO;
        self.parts[self.cur_part].rot_velocity_local = Vec3::ZERO;
        self.force_sum = Vec3::ZERO;
        self.torque_sum = Vec3::ZERO;
    }

    pub fn wake_touching(&mut self, env: &mut DynEnv) {
        for tid in self.touching.drain(..) {
            if let Some(peer) = env.peers.get_mut(&tid) {
                if !peer.awake {
                    peer.awake = true;
                    peer.act_state = ACTSTATE_ACTIVE;
                    peer.woke = true;
                }
            }
        }
    }

    pub fn add_force(&mut self, point: Vec3, force: Vec3, env: &mut DynEnv) {
        self.force_sum += force;
        let rel = point - self.parts[self.cur_part].pose.pos;
        self.torque_sum += rel.cross(force);
        if !self.awake {
            self.awake = true;
            self.base
                .set_act_state(ACTSTATE_ACTIVE, &mut env.act_state_changed);
            self.woke = true;
            self.wake_touching(env);
        }
        self.sleep_delay = 5;
        self.in_contact = false;
    }

    pub fn external_impuls(&mut self, point: Vec3, impulse: Vec3, env: &mut DynEnv) {
        let p = &mut self.parts[self.cur_part];
        let rel = point - p.pose.pos;
        let push = impulse * -(self.restitution + 1.0);
        p.velocity -= push * self.inv_mass;
        p.rot_velocity -= rel.cross(push);
        p.rot_velocity_local = p.rot_velocity.transform_point(&p.inv_matrix);
        if !self.awake {
            self.awake = true;
            self.base
                .set_act_state(ACTSTATE_ACTIVE, &mut env.act_state_changed);
            self.woke = true;
            self.wake_touching(env);
        }
        self.sleep_delay = 5;
        self.in_contact = false;
    }

    pub fn init_mass(&mut self) -> i32 {
        if self.density <= 0.0 {
            self.density = 1.0;
        }
        if self.friction <= 0.0 {
            self.friction = 0.1;
        }
        if self.restitution <= 0.0 {
            self.restitution = 0.1;
        }
        if self.side_friction <= 0.0 {
            self.side_friction = 0.1;
        }
        let (bb, scale) = self
            .frame
            .as_ref()
            .map_or((BBox::default(), Vec3::ONE), |f| (f.bvol.bbox, f.scale));
        let extent_x = (bb.max.x - bb.min.x) * scale.x * 0.5;
        self.half_size.x = extent_x;
        self.half_size.y = (bb.max.y - bb.min.y) * scale.y * 0.5;
        self.half_size.z = (bb.max.z - bb.min.z) * scale.z * 0.5;
        if self.is_cylinder {
            let radius = extent_x + (self.half_size.z - extent_x) * 0.5;
            self.half_size.x = radius;
            self.half_size.z = radius;
            let mut m =
                self.half_size.y * self.half_size.x * self.half_size.x * self.density * (2.0 * PI);
            if m < 0.1 {
                m = 0.1;
            }
            self.inv_mass = 1.0 / m;
            self.mass = m;
            let t = 3.0 * (self.half_size.x * self.half_size.x);
            let h2 = self.half_size.y * self.half_size.y * 4.0 + t;
            self.inv_inertia.x = 12.0 / (h2 * m);
            self.inv_inertia.y = 4.0 / ((self.half_size.x * self.half_size.x + 1.0 / 3.0) * m);
            self.inv_inertia.z = 12.0 / (h2 * m);
            self.inertia.x = h2 * m * (1.0 / 12.0);
            self.inertia.y = (self.half_size.x * self.half_size.x + 1.0 / 3.0) * m * 0.25;
            self.inertia.z = h2 * m * (1.0 / 12.0);
        } else {
            let mut m = self.half_size.z * self.half_size.y * extent_x * self.density * 8.0;
            if m < 0.1 {
                m = 0.1;
            }
            self.inv_mass = 1.0 / m;
            self.mass = m;
            let hx = self.half_size.x;
            let hy = self.half_size.y;
            let hz = self.half_size.z;
            self.inv_inertia.x = 3.0 / ((hz * hz + hy * hy) * m);
            self.inv_inertia.y = 3.0 / ((hx * hx + hz * hz) * m);
            self.inv_inertia.z = 3.0 / ((hy * hy + hx * hx) * m);
            self.inertia.x = (hy * hy + hz * hz) * m / 3.0;
            self.inertia.y = (hx * hx + hz * hz) * m / 3.0;
            self.inertia.z = (hy * hy + hx * hx) * m / 3.0;
        }
        1
    }

    pub fn orthonormalize(m: &mut Mat4) {
        let x = m.row(0).normalized();
        let z = x.cross(m.row(1)).normalized();
        let y = z.cross(x).normalized();
        m.set_row(0, x);
        m.set_row(1, y);
        m.set_row(2, z);
    }

    pub fn clamp_matrix(m: &mut Mat4) {
        for row in &mut m.m {
            for cell in row.iter_mut() {
                *cell = cell.clamp(-1000.0, 1000.0);
            }
        }
    }

    pub fn transpose_rot(m: &Mat4) -> Mat4 {
        Mat4 {
            m: [
                [m.m[0][0], m.m[1][0], m.m[2][0], 0.0],
                [m.m[0][1], m.m[1][1], m.m[2][1], 0.0],
                [m.m[0][2], m.m[1][2], m.m[2][2], 0.0],
                [0.0, 0.0, 0.0, 1.0],
            ],
        }
    }

    fn rotate_matrix(src: &Mat4, rot: Vec3, dt: f32) -> Mat4 {
        let mut dst = *src;
        for i in 0..3 {
            dst.m[i][0] = src.m[i][0] + (src.m[i][2] * rot.y - rot.z * src.m[i][1]) * dt;
            dst.m[i][1] = src.m[i][1] + (src.m[i][0] * rot.z - src.m[i][2] * rot.x) * dt;
            dst.m[i][2] = src.m[i][2] + (rot.x * src.m[i][1] - src.m[i][0] * rot.y) * dt;
        }
        dst
    }

    fn place_frame(&mut self, mut pose: DynPose) {
        Self::clamp_matrix(&mut pose.matrix);
        if let Some(frm) = self.frame.as_mut() {
            frm.set_pos(pose.pos);
            frm.set_dir1(pose.matrix.row(2), pose.matrix.row(1));
        }
    }

    fn calc_forces(&mut self, part_idx: usize) {
        let m_row1 = self.frame_matrix().row(1);
        let p = &mut self.parts[part_idx];
        p.force = self.force_sum + DYN_GRAVITY * self.mass + p.velocity * (-self.linear_drag * self.mass);
        p.torque = self.torque_sum + p.rot_velocity_local.mul_comp(self.inertia) * (-self.angular_drag);
        if self.in_contact {
            let v = p.velocity;
            let mut fr = Vec3::ZERO;
            let mut used_cyl = false;
            if self.is_cylinder {
                let ci_ok = self.contact_index < 0
                    || ((self.contact_index as usize) < DYN_NUM_RING
                        && (m_row1.angle_to(self.ring[self.contact_index as usize].normal) - FRAC_PI_2)
                            .abs()
                            <= PI / 10.0);
                if ci_ok {
                    let d = m_row1.normalized();
                    let n = (d * v.dot(d)).normalized();
                    let f = -DYN_GRAVITY.y * self.mass;
                    fr = n * (f * self.friction);
                    let e = v.cross(d).cross(d);
                    let n2 = e.normalized();
                    let t = n2 * v.dot(n2);
                    if self.half_size.x != 0.0 {
                        fr += t * (0.01 / self.half_size.x * self.side_friction * f);
                    }
                    used_cyl = true;
                }
            }
            if !used_cyl {
                let vn = v.normalized();
                let f = -DYN_GRAVITY.y * self.mass;
                fr = vn * (f * self.friction);
            }
            p.force -= fr;
            if self.num_support_points > 0 {
                let share = fr * (1.0 / self.num_support_points as f32);
                for sp in self.support_points.iter().take(self.num_support_points) {
                    p.torque -= (*sp - p.pose.pos).cross(share);
                }
            }
            let denom = p.velocity.dot(p.velocity) * self.mass * 0.5;
            let raw_ratio = if denom > MRG_ZERO {
                p.rot_velocity_local
                    .mul_comp(self.inertia)
                    .dot(p.rot_velocity_local)
                    * 0.5
                    / denom
            } else {
                10.0
            };
            let ratio = raw_ratio.clamp(0.1, 10.0) * self.angular_drag * self.friction;
            p.torque += p.rot_velocity_local.mul_comp(self.inertia) * (ratio * -30.0);
        }
    }

    fn integrate_step(&mut self, dt: f32) {
        let cur = self.parts[self.cur_part];
        let mut next = self.parts[self.next_part];
        next.pose.pos = cur.pose.pos + cur.velocity * dt;
        next.pose.matrix = Self::rotate_matrix(&cur.pose.matrix, cur.rot_velocity_local, dt);
        next.velocity = cur.force * (dt * self.inv_mass) + cur.velocity;
        next.rot_velocity = cur.torque * dt + cur.rot_velocity;
        self.step_count += 1;
        if self.step_count % 3 == 0 {
            Self::clamp_matrix(&mut next.pose.matrix);
        }
        Self::orthonormalize(&mut next.pose.matrix);
        Self::clamp_matrix(&mut next.inv_matrix);
        let pm = next.pose.matrix.m;
        for i in 0..3 {
            next.inv_matrix.m[i][0] = (pm[2][0] * pm[2][i]
                + pm[0][0] * pm[0][i]
                + pm[1][0] * pm[1][i])
                * self.inv_inertia.x;
            next.inv_matrix.m[i][1] = (pm[2][1] * pm[2][i]
                + pm[1][1] * pm[1][i]
                + pm[0][1] * pm[0][i])
                * self.inv_inertia.y;
            next.inv_matrix.m[i][2] = (pm[0][2] * pm[0][i]
                + pm[2][2] * pm[2][i]
                + pm[1][2] * pm[1][i])
                * self.inv_inertia.z;
        }
        next.rot_velocity_local = next.rot_velocity.transform_point(&next.inv_matrix);
        self.parts[self.next_part] = next;
    }

    fn apply_contact(&mut self, part_idx: usize, normal: Vec3, point: Vec3, vel: Vec3) -> bool {
        let p = &mut self.parts[part_idx];
        let rel = point - p.pose.pos;
        let num = -(vel.dot(normal) * (self.restitution + 1.0));
        let t = rel.cross(normal);
        let denom = t.transform_point(&p.inv_matrix).cross(rel).dot(normal) + self.inv_mass;
        let j = if denom.abs() > MRG_ZERO { num / denom } else { 0.0 };
        let imp = normal * j;
        let result = imp.magnitude() >= 1.0e-8;
        p.velocity += imp * self.inv_mass;
        p.rot_velocity += rel.cross(imp);
        p.rot_velocity_local = p.rot_velocity.transform_point(&p.inv_matrix);
        result
    }

    fn contact_dyn(
        &mut self,
        part_idx: usize,
        normal: Vec3,
        point: Vec3,
        vel: Vec3,
        other_id: u32,
        env: &mut DynEnv,
    ) -> bool {
        let peer = env.peers.get(&other_id).cloned().unwrap_or_default();
        let their_rel = point - peer.pose_pos;
        let their_vel = peer.rot_velocity_local.cross(their_rel) + peer.velocity;
        let mine = &mut self.parts[part_idx];
        let rel = point - mine.pose.pos;
        let j_num = normal.dot(vel - their_vel);
        let term_mine = rel
            .cross(normal)
            .transform_point(&mine.inv_matrix)
            .cross(rel);
        let term_theirs = their_rel
            .cross(normal)
            .transform_point(&peer.inv_matrix)
            .cross(their_rel);
        let denom = normal.dot(term_mine + term_theirs) + peer.inv_mass + self.inv_mass;
        let j = if denom.abs() > MRG_ZERO {
            j_num / denom
        } else {
            0.0
        };
        let impulse = normal * j;
        let push = impulse * -(self.restitution + 1.0);
        mine.velocity += push * self.inv_mass;
        mine.rot_velocity += rel.cross(push);
        mine.rot_velocity_local = mine.rot_velocity.transform_point(&mine.inv_matrix);
        env.outbound_collisions.push(DynOutboundCollision {
            target_id: other_id,
            point,
            impulse_or_vel: impulse,
            normal,
            mass: self.mass,
        });
        true
    }

    fn contact_actor(
        &mut self,
        part_idx: usize,
        normal: Vec3,
        point: Vec3,
        vel: Vec3,
        other_id: u32,
        env: &mut DynEnv,
    ) -> bool {
        let mine = &mut self.parts[part_idx];
        let arm = point - mine.pose.pos;
        let f = vel.dot(normal);
        let t = arm
            .cross(normal)
            .transform_point(&mine.inv_matrix)
            .cross(arm);
        let inv_f = if f.abs() > MRG_ZERO { 1.0 / f } else { 0.0 };
        let denom = t.dot(normal) + inv_f + self.inv_mass;
        let g = if denom.abs() > MRG_ZERO {
            f / denom
        } else {
            0.0
        };
        let impulse = normal * g;
        let imp = impulse * -(1.0 + self.restitution);
        mine.velocity += imp * self.inv_mass;
        mine.rot_velocity += arm.cross(imp);
        mine.rot_velocity_local = mine.rot_velocity.transform_point(&mine.inv_matrix);
        env.outbound_collisions.push(DynOutboundCollision {
            target_id: other_id,
            point,
            impulse_or_vel: impulse,
            normal,
            mass: self.mass,
        });
        true
    }

    fn add_contact(
        &mut self,
        normal: Vec3,
        plane_d: f32,
        actor_id: Option<u32>,
        actor_type: i32,
    ) -> i32 {
        let mut free_idx: i32 = -1;
        let mut idx = self.ring_start;
        for _ in 0..self.ring_count {
            let d = self.ring[idx].normal - normal;
            if d.dot(d) < 0.0001 && (self.ring[idx].plane_d - plane_d).abs() < 0.01 {
                return idx as i32;
            }
            if self.ring[idx].normal == Vec3::ZERO {
                free_idx = idx as i32;
            }
            idx = (idx + 1) % DYN_NUM_RING;
        }
        let target = if free_idx == -1 {
            let slot = (self.ring_start + self.ring_count) % DYN_NUM_RING;
            self.ring_count += 1;
            slot
        } else {
            free_idx as usize
        };
        if self.ring_count > DYN_NUM_RING {
            self.ring_count = DYN_NUM_RING;
            self.ring_start = (self.ring_start + 1) % DYN_NUM_RING;
        }
        self.ring[target] = DynRingContact {
            normal,
            plane_d,
            actor_id,
            actor_type,
        };
        target as i32
    }

    fn remove_contact(&mut self, index: i32) {
        if index < 0 {
            return;
        }
        let mut i = self.ring_start;
        for _ in 0..self.ring_count {
            if i as i32 == index {
                self.ring[i].normal = Vec3::ZERO;
            }
            i = (i + 1) % DYN_NUM_RING;
        }
    }

    fn line_vs_box(&self, from: Vec3, to: Vec3) -> (Vec3, Vec3, bool) {
        if self.is_cylinder {
            return (to, Vec3::ZERO, false);
        }
        let (m, scale) = self
            .frame
            .as_ref()
            .map_or((Mat4::IDENTITY, Vec3::ONE), |f| (f.matrix, f.scale));
        let sx = if scale.x != 0.0 { 1.0 / scale.x } else { 1.0 };
        let sy = if scale.y != 0.0 { 1.0 / scale.y } else { 1.0 };
        let sz = if scale.z != 0.0 { 1.0 / scale.z } else { 1.0 };
        let axis = [
            -m.row(2) * sz,
            m.row(0) * sx,
            m.row(2) * sz,
            -m.row(0) * sx,
            m.row(1) * sy,
            -m.row(1) * sy,
        ];
        let corner_min = self.corners[0].transform_point(&m);
        let corner_max = self.corners[6].transform_point(&m);
        let dist = [
            -axis[0].dot(corner_min),
            -axis[1].dot(corner_max),
            -axis[2].dot(corner_max),
            -axis[3].dot(corner_min),
            -axis[4].dot(corner_max),
            -axis[5].dot(corner_min),
        ];
        let delta = to - from;
        for i in 0..4 {
            let nrm = axis[i];
            if nrm.angle_to(delta) > FRAC_PI_2 {
                let denom = nrm.dot(delta);
                if denom.abs() < MRG_ZERO {
                    continue;
                }
                let t = -(nrm.dot(from) + dist[i]) / denom;
                if t > 1.0 {
                    let over = delta * (t - 1.0);
                    let sq = over.magnitude_sq();
                    if sq >= MRG_ZERO && ((sq - 1.0).abs() < 1.0e-8 || sq.sqrt() > 0.001) {
                        continue;
                    }
                }
                let pt = delta * t + from;
                let mut inside = true;
                for j in 0..4 {
                    if j == i {
                        continue;
                    }
                    if pt.dot(axis[j]) + dist[j] >= 0.0 {
                        inside = false;
                        break;
                    }
                }
                if inside {
                    return (pt, nrm, true);
                }
            }
        }
        (to, Vec3::ZERO, false)
    }

    fn test_obb(rot: &Mat4, dist: Vec3, half_a: Vec3, half_b: Vec3) -> bool {
        let mut ar = [[0.0_f32; 3]; 3];
        for (ar_row, r_row) in ar.iter_mut().zip(rot.m.iter()) {
            for (dst, &src) in ar_row.iter_mut().zip(r_row.iter()) {
                *dst = src.abs();
            }
        }
        let r = rot.m;
        if dist.x.abs() > ar[0][1] * half_b.y + ar[0][2] * half_b.z + ar[0][0] * half_b.x + half_a.x
        {
            return false;
        }
        if (r[0][0] * dist.x + dist.z * r[2][0] + dist.y * r[1][0]).abs()
            > ar[1][0] * half_a.y + ar[2][0] * half_a.z + ar[0][0] * half_a.x + half_b.x
        {
            return false;
        }
        if dist.y.abs() > ar[1][1] * half_b.y + ar[1][2] * half_b.z + ar[1][0] * half_b.x + half_a.y
        {
            return false;
        }
        if dist.z.abs() > ar[2][2] * half_b.z + ar[2][1] * half_b.y + ar[2][0] * half_b.x + half_a.z
        {
            return false;
        }
        if (dist.z * r[2][1] + dist.y * r[1][1] + dist.x * r[0][1]).abs()
            > ar[1][1] * half_a.y + ar[2][1] * half_a.z + ar[0][1] * half_a.x + half_b.y
        {
            return false;
        }
        if (dist.z * r[2][2] + dist.y * r[1][2] + dist.x * r[0][2]).abs()
            > ar[2][2] * half_a.z + ar[1][2] * half_a.y + ar[0][2] * half_a.x + half_b.z
        {
            return false;
        }
        if (dist.z * r[1][0] - dist.y * r[2][0]).abs()
            > ar[2][0] * half_a.y + ar[0][2] * half_b.y + ar[0][1] * half_b.z + ar[1][0] * half_a.z
        {
            return false;
        }
        if (dist.z * r[1][1] - dist.y * r[2][1]).abs()
            > ar[0][2] * half_b.x + ar[0][0] * half_b.z + ar[2][1] * half_a.y + ar[1][1] * half_a.z
        {
            return false;
        }
        if (dist.z * r[1][2] - dist.y * r[2][2]).abs()
            > ar[0][1] * half_b.x + ar[0][0] * half_b.y + ar[1][2] * half_a.z + ar[2][2] * half_a.y
        {
            return false;
        }
        if (dist.x * r[2][0] - dist.z * r[0][0]).abs()
            > ar[1][1] * half_b.z + ar[1][2] * half_b.y + ar[0][0] * half_a.z + ar[2][0] * half_a.x
        {
            return false;
        }
        if (dist.x * r[2][1] - dist.z * r[0][1]).abs()
            > ar[1][0] * half_b.z + ar[0][1] * half_a.z + ar[2][1] * half_a.x + ar[1][2] * half_b.x
        {
            return false;
        }
        if (dist.x * r[2][2] - dist.z * r[0][2]).abs()
            > ar[1][0] * half_b.y + ar[0][2] * half_a.z + ar[2][2] * half_a.x + ar[1][1] * half_b.x
        {
            return false;
        }
        if (dist.y * r[0][0] - dist.x * r[1][0]).abs()
            > ar[2][2] * half_b.y + ar[2][1] * half_b.z + ar[0][0] * half_a.y + ar[1][0] * half_a.x
        {
            return false;
        }
        if (dist.y * r[0][1] - dist.x * r[1][1]).abs()
            > ar[0][1] * half_a.y + ar[2][0] * half_b.z + ar[1][1] * half_a.x + ar[2][2] * half_b.x
        {
            return false;
        }
        (dist.y * r[0][2] - dist.x * r[1][2]).abs()
            <= ar[0][2] * half_a.y
                + ar[2][0] * half_b.y
                + ar[1][2] * half_a.x
                + ar[2][1] * half_b.x
    }

    fn boxes_overlap(&self, other: &DynPeerBody) -> bool {
        let mut m1 = self.frame_matrix();
        let mut m2 = other.frame_matrix;
        let pos1 = m1.row(3);
        let pos2 = m2.row(3);
        m1.set_row(3, Vec3::ZERO);
        m2.set_row(3, Vec3::ZERO);
        let scale = self.frame.as_ref().map_or(Vec3::ONE, |f| f.scale);
        if scale != Vec3::ONE {
            if scale.x != 0.0 {
                m1.set_row(0, m1.row(0) / scale.x);
                m2.set_row(0, m2.row(0) / scale.x);
            }
            if scale.y != 0.0 {
                m1.set_row(1, m1.row(1) / scale.y);
                m2.set_row(1, m2.row(1) / scale.y);
            }
            if scale.z != 0.0 {
                m1.set_row(2, m1.row(2) / scale.z);
                m2.set_row(2, m2.row(2) / scale.z);
            }
        }
        let rel = Self::transpose_rot(&m1).mul_affine(&m2);
        let dist = (pos2 - pos1).transform_point(&m1);
        Self::test_obb(&rel, dist, self.half_size, other.half_size)
    }

    fn find_contacts(&mut self, part_idx: usize, env: &DynEnv) -> i32 {
        self.hit_state = 2;
        if self.ring_count == 0 {
            return self.hit_state;
        }
        self.hit_time = -1.0;
        self.num_hits = 0;
        self.hits_n = 0;
        let mut last_corner: i32 = -1;
        let part = self.parts[part_idx];
        let cur_pose_pos = self.parts[self.cur_part].pose.pos;

        if !self.is_cylinder {
            for i in 0..DYN_NUM_CORNERS {
                let mut idx = self.ring_start;
                for _ in 0..self.ring_count {
                    let rc = self.ring[idx];
                    if rc.normal != Vec3::ZERO {
                        let dist = self.world_corners[i].dot(rc.normal) + rc.plane_d;
                        if dist < -0.001 {
                            let dist_prev =
                                rc.normal.dot(self.prev_world_corners[i]) + rc.plane_d;
                            if dist_prev < -0.001 {
                                if let Some(oid) = rc.actor_id {
                                    if matches!(rc.actor_type, ACTOR_DYN_OBJECT | ACTOR_CAR) {
                                        if let Some(peer) = env.peers.get(&oid) {
                                            if !self.boxes_overlap(peer) {
                                                idx = (idx + 1) % DYN_NUM_RING;
                                                continue;
                                            }
                                        }
                                    }
                                }
                                if dist_prev < -0.4 {
                                    idx = (idx + 1) % DYN_NUM_RING;
                                    continue;
                                }
                                self.push_offset = rc.normal * dist_prev;
                                self.hit_state = 3;
                                return self.hit_state;
                            }
                            self.hit_state = 0;
                            if self.hits_n < DYN_MAX_HIT_LIST {
                                self.hits_corner_idx[self.hits_n] = i;
                                self.hits_ring_indices[self.hits_n] = idx;
                                self.hits_n += 1;
                            }
                            let t = if dist_prev >= 0.001 {
                                dist_prev / (dist_prev - dist)
                            } else {
                                0.000_01
                            };
                            if t < self.hit_time || self.hit_time == -1.0 {
                                self.hit_time = t;
                            }
                        } else if dist < 0.001 && self.hit_state != 0 {
                            let rel = self.world_corners[i] - part.pose.pos;
                            let v = part.rot_velocity_local.cross(rel) + part.velocity;
                            if v.dot(rc.normal) < 0.0 {
                                self.hit_state = 1;
                                if last_corner != i as i32 && self.num_hits < DYN_MAX_HITS {
                                    self.hit_contact[self.num_hits] = idx;
                                    self.hit_pos[self.num_hits] = self.world_corners[i];
                                    last_corner = i as i32;
                                    self.num_hits += 1;
                                }
                            }
                        }
                    }
                    idx = (idx + 1) % DYN_NUM_RING;
                }
            }
        } else {
            let mut transposed = false;
            let mut rot = Mat4::IDENTITY;
            for i in 0..2 {
                let mut idx = self.ring_start;
                for _ in 0..self.ring_count {
                    let rc = self.ring[idx];
                    if rc.normal != Vec3::ZERO {
                        let point = Self::cylinder_contact_point(
                            self.world_corners[i],
                            part.pose.pos,
                            rc.normal,
                            self.half_size.x,
                        );
                        let dist = point.dot(rc.normal) + rc.plane_d;
                        if dist < -0.001 {
                            let point_prev = Self::cylinder_contact_point(
                                self.prev_world_corners[i],
                                cur_pose_pos,
                                rc.normal,
                                self.half_size.x,
                            );
                            let dist_prev = point_prev.dot(rc.normal) + rc.plane_d;
                            if dist_prev < -0.001 {
                                if let Some(oid) = rc.actor_id {
                                    if matches!(rc.actor_type, ACTOR_DYN_OBJECT | ACTOR_CAR) {
                                        if let Some(peer) = env.peers.get(&oid) {
                                            if !self.boxes_overlap(peer) {
                                                idx = (idx + 1) % DYN_NUM_RING;
                                                continue;
                                            }
                                        }
                                    }
                                }
                                if dist_prev < -0.4 {
                                    idx = (idx + 1) % DYN_NUM_RING;
                                    continue;
                                }
                                self.push_offset = rc.normal * dist_prev;
                                self.hit_state = 3;
                                return self.hit_state;
                            }
                            self.hit_state = 0;
                            if self.hits_n < DYN_MAX_HIT_LIST {
                                self.hits_ring_indices[self.hits_n] = idx;
                                self.hits_corner_idx[self.hits_n] = i;
                                self.hits_n += 1;
                            }
                            let t = if dist_prev >= 0.001 {
                                dist_prev / (dist_prev - dist)
                            } else {
                                0.05
                            };
                            if t < self.hit_time || self.hit_time == -1.0 {
                                self.hit_time = t;
                            }
                        } else if dist < 0.001 && self.hit_state != 0 {
                            let rel_hit = point - part.pose.pos;
                            if !transposed {
                                transposed = true;
                                rot = Self::transpose_rot(&part.pose.matrix);
                            }
                            let mut v = part.rot_velocity_local.rotate_by_matrix(&rot);
                            v.y = 0.0;
                            v = v.rotate_by_matrix(&part.pose.matrix);
                            let vel = v.cross(rel_hit) + part.velocity;
                            if vel.dot(rc.normal) < 0.0 {
                                self.hit_state = 1;
                                if self.num_hits < DYN_MAX_HITS {
                                    self.hit_contact[self.num_hits] = idx;
                                    self.hit_pos[self.num_hits] = point;
                                    self.num_hits += 1;
                                }
                            }
                        }
                    }
                    idx = (idx + 1) % DYN_NUM_RING;
                }
            }
        }
        self.hit_state
    }

    fn cylinder_contact_point(corner: Vec3, center: Vec3, normal: Vec3, radius: f32) -> Vec3 {
        let point = corner - normal * radius;
        let rel = corner - center;
        let rel_sq = rel.dot(rel);
        if rel_sq < MRG_ZERO {
            return corner;
        }
        let off = point - corner;
        let perp = off + rel * -(off.dot(rel) / rel_sq);
        let len = perp.magnitude();
        if len != 0.0 {
            perp * (radius / len) + corner
        } else {
            corner
        }
    }

    fn resolve_contacts(&mut self, part_idx: usize) -> i32 {
        self.hit_state = 2;
        let mut last_corner: i32 = -1;
        self.num_hits = 0;
        let part = self.parts[part_idx];
        let rot = if self.is_cylinder {
            Self::transpose_rot(&part.pose.matrix)
        } else {
            Mat4::IDENTITY
        };
        for k in 0..self.hits_n {
            let idx = self.hits_ring_indices[k];
            let c = self.hits_corner_idx[k];
            let rc = self.ring[idx];
            if !self.is_cylinder {
                let dist = self.world_corners[c].dot(rc.normal) + rc.plane_d;
                if dist < 0.001 {
                    let rel = self.world_corners[c] - part.pose.pos;
                    let v = part.rot_velocity_local.cross(rel) + part.velocity;
                    if v.dot(rc.normal) < 0.0 {
                        self.hit_state = 1;
                        if last_corner != c as i32 && self.num_hits < DYN_MAX_HITS {
                            self.hit_contact[self.num_hits] = idx;
                            last_corner = c as i32;
                            self.hit_pos[self.num_hits] = self.world_corners[c];
                            self.num_hits += 1;
                        }
                    }
                }
            } else {
                let point = Self::cylinder_contact_point(
                    self.world_corners[c],
                    part.pose.pos,
                    rc.normal,
                    self.half_size.x,
                );
                let dist = point.dot(rc.normal) + rc.plane_d;
                if dist < 0.001 {
                    let rel_hit = point - part.pose.pos;
                    let mut v = part.rot_velocity_local.rotate_by_matrix(&rot);
                    v.y = 0.0;
                    v = v.rotate_by_matrix(&part.pose.matrix);
                    let vel = part.velocity + v.cross(rel_hit);
                    if vel.dot(rc.normal) < 0.0 {
                        self.hit_state = 1;
                        if self.num_hits < DYN_MAX_HITS {
                            self.hit_contact[self.num_hits] = idx;
                            self.hit_pos[self.num_hits] = point;
                            self.num_hits += 1;
                        }
                    }
                }
            }
        }
        self.hit_state
    }
}

// ============================================================================
// Section 3: C_door (`game/actors/C_door.cpp`, 10 functions)
// ============================================================================

/// Door movement state matching `C_door::E_state` (`C_door.h:47-53`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[repr(u8)]
pub enum DoorState {
    Open = 0,
    #[default]
    Closed = 1,
    Opening = 2,
    Closing = 3,
}

impl DoorState {
    pub fn from_u8(v: u8) -> Self {
        match v {
            0 => Self::Open,
            1 => Self::Closed,
            2 => Self::Opening,
            3 => Self::Closing,
            _ => Self::Closed,
        }
    }
}

/// Door using-object payload matching `C_using_object::S_using_object` usage in `C_door`.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct DoorUsingObject {
    pub pos: Vec3,
    pub radius_sq: f32,
    pub flags: u32,
    pub actor_id: u32,
    pub item_id: u16,
    pub ammo_loaded: i32,
}

/// Broken glass record emitted by `C_door::Hit`.
#[derive(Debug, Clone, PartialEq)]
pub struct BrokenDoorGlass {
    pub frame_name: String,
    pub dir: Vec3,
    pub sound: String,
    pub debris: bool,
}

/// Host world environment for `DoorActor`.
#[derive(Debug, Clone, Default)]
pub struct DoorEnv {
    pub broken_glasses: Vec<BrokenDoorGlass>,
    pub using_added: Vec<u32>,
    pub using_removed: Vec<u32>,
    pub dyn_updated: Vec<u32>,
    pub dyn_erased: Vec<u32>,
    pub act_state_changed: bool,
}

fn fixed_cstr_16(s: &str) -> [u8; 16] {
    let mut out = [0u8; 16];
    let bytes = s.as_bytes();
    let len = bytes.len().min(15);
    out[..len].copy_from_slice(&bytes[..len]);
    out
}

/// Faithful pure-std behavioral model of `C_door` (`game/actors/C_door.h`, `C_door.cpp`).
#[derive(Debug, Clone)]
pub struct DoorActor {
    pub base: ActorBase,
    pub frame: Option<SimpleFrame>,
    pub state: DoorState,
    pub angle: f32,
    pub coll: DynamicCollObject,
    pub inv_matrix: Mat4,
    pub rot: Quat,
    pub door_flags: u32,
    pub passive: bool,
    pub open_away: bool,
    pub reverse: bool,
    pub max_angle: f32,
    pub open: bool,
    pub locked: bool,
    pub open_speed: f32,
    pub close_speed: f32,
    pub open_sound: [u8; 16],
    pub close_sound: [u8; 16],
    pub lock_sound: [u8; 16],
    pub lock_sound_time: u32,
    pub in_omni_sector: bool,
    pub normal: Vec3,
    pub leaf_end: Vec3,
    pub using_object: DoorUsingObject,
}

impl Default for DoorActor {
    fn default() -> Self {
        Self::new(1)
    }
}

impl DoorActor {
    /// Faithful `C_door::C_door` constructor defaults (`C_door.cpp:17-34`).
    pub fn new(id: u32) -> Self {
        Self {
            base: ActorBase::new(id, ACTOR_DOOR),
            frame: Some(SimpleFrame::default()),
            state: DoorState::Closed,
            angle: 0.0,
            coll: DynamicCollObject {
                coll_type: DYNCOLL_OBB,
                flags: DYNCOLLF_BOX,
                owner_id: Some(id),
                ..DynamicCollObject::default()
            },
            inv_matrix: Mat4::IDENTITY,
            rot: Quat::IDENTITY,
            door_flags: 0,
            passive: false,
            open_away: true,
            reverse: false,
            max_angle: FRAC_PI_2,
            open: false,
            locked: false,
            open_speed: 0.004,
            close_speed: 0.004,
            open_sound: fixed_cstr_16("d_woodop.wav"),
            close_sound: fixed_cstr_16("d_woodcl.wav"),
            lock_sound: fixed_cstr_16("d_woodlo.wav"),
            lock_sound_time: 0,
            in_omni_sector: false,
            normal: Vec3::UNIT_Z,
            leaf_end: Vec3::ZERO,
            using_object: DoorUsingObject {
                actor_id: id,
                item_id: GAMEITEM_SPECIAL_ACTION,
                ammo_loaded: USING_ACTION_OPEN_DOOR,
                ..DoorUsingObject::default()
            },
        }
    }

    /// Faithful `C_door::TurnFrame` (`C_door.h:134-157`).
    pub fn turn_frame(&mut self, env: &mut DoorEnv) {
        let mut axis = Vec3::UNIT_Y;
        if self.reverse {
            axis *= -1.0;
        }
        let Some(frm) = self.frame.as_mut() else {
            return;
        };
        let mut m = frm.matrix;
        m.m[3][0] = 0.0;
        m.m[3][1] = 0.0;
        m.m[3][2] = 0.0;
        axis = axis.transform_point(&m);
        let q = self.rot.mul_quat(Quat::from_axis_angle(axis, self.angle));
        frm.set_rot(q);
        frm.update();
        if (self.door_flags & DOORF_NO_COLL) == 0 {
            self.inv_matrix = frm.matrix;
            self.inv_matrix.invert();
            self.coll.matrix = frm.matrix;
            self.coll.inv_matrix = self.inv_matrix;
            self.coll.bsphere.pos = frm.bvol.bsphere.pos.transform_point(&frm.matrix);
            env.dyn_updated.push(self.base.id);
        }
    }

    /// `C_door::DuplicateFrom` (`0x004393c0`, RVA `0x393c0`, `C_door.cpp:52`).
    ///
    /// Copies all mission settings EXCEPT `passive`, matching the exact VC6 implementation.
    pub fn duplicate_from(&mut self, src: &Self) {
        self.open_away = src.open_away;
        self.reverse = src.reverse;
        self.max_angle = src.max_angle;
        self.open = src.open;
        self.locked = src.locked;
        self.open_speed = src.open_speed;
        self.close_speed = src.close_speed;
        self.open_sound = src.open_sound;
        self.close_sound = src.close_sound;
        self.lock_sound = src.lock_sound;
        self.in_omni_sector = src.in_omni_sector;
    }

    /// `C_door::Hit` (`0x00439480`, RVA `0x39480`, `C_door.cpp:71`).
    pub fn hit(&self, ev: &HitEvent, env: &mut DoorEnv) -> bool {
        if let Some(ref prop) = ev.hit_frame_property {
            if prop.contains("glass") {
                let dir = ev.v1.normalized();
                env.broken_glasses.push(BrokenDoorGlass {
                    frame_name: ev
                        .hit_frame_name
                        .clone()
                        .unwrap_or_else(|| "glass".to_string()),
                    dir,
                    sound: "lustr1.wav".to_string(),
                    debris: true,
                });
            }
        }
        true
    }

    /// `C_door::AI` (`0x004399c0`, RVA `0x399c0`, `C_door.cpp:151`).
    pub fn ai(&mut self, time: u32, env: &mut DoorEnv) {
        match self.state {
            DoorState::Opening => {
                self.angle += time as f32 * self.open_speed;
                if self.angle >= self.max_angle {
                    self.angle = self.max_angle;
                    self.state = DoorState::Open;
                    self.base
                        .set_act_state(ACTSTATE_INACTIVE, &mut env.act_state_changed);
                    if (self.door_flags & DOORF_NO_USE) == 0 {
                        self.using_object.ammo_loaded = USING_ACTION_CLOSE_DOOR;
                    }
                }
                self.turn_frame(env);
            }
            DoorState::Closing => {
                self.angle -= time as f32 * self.close_speed;
                if self.angle <= 0.0 {
                    self.angle = 0.0;
                    self.state = DoorState::Closed;
                    self.base
                        .set_act_state(ACTSTATE_INACTIVE, &mut env.act_state_changed);
                    if (self.door_flags & DOORF_NO_USE) == 0 {
                        self.using_object.ammo_loaded = USING_ACTION_OPEN_DOOR;
                    }
                }
                self.turn_frame(env);
            }
            DoorState::Open | DoorState::Closed => {}
        }
    }

    /// `C_door::NetDirect` (`0x00439e90`, RVA `0x39e90`, `C_door.cpp:189`).
    pub fn net_direct(&mut self, time: u32, env: &mut DoorEnv) {
        let s = self.state as u8;
        if (DoorState::Opening as u8..=DoorState::Closing as u8).contains(&s) {
            self.ai(time, env);
        }
    }

    /// `C_door::SaveData` (`0x0043ae50`, RVA `0x3ae50`, `C_door.cpp:427`).
    pub fn save_data(&self, chunk: &mut ChunkBuffer) -> bool {
        chunk.write_i32(DOOR_DATA_VERSION);
        chunk.write_bool(self.passive);
        chunk.write_bool(self.open_away);
        chunk.write_bool(self.reverse);
        chunk.write_f32(self.max_angle);
        chunk.write_bool(self.open);
        chunk.write_bool(self.locked);
        chunk.write_f32(self.open_speed);
        chunk.write_f32(self.close_speed);
        chunk.write_bytes(&self.open_sound);
        chunk.write_bytes(&self.close_sound);
        chunk.write_bytes(&self.lock_sound);
        chunk.write_bool(self.in_omni_sector);
        true
    }

    /// `C_door::LoadData` (`0x0043b030`, RVA `0x3b030`, `C_door.cpp:449`).
    ///
    /// Handles versions 5, 6, 7, and 8 (`DOOR_DATA_VERSION`) with exact field layout per version.
    pub fn load_data(&mut self, chunk: &mut ChunkBuffer) -> bool {
        let Some(version) = chunk.read_i32() else {
            return false;
        };
        match version {
            DOOR_DATA_VERSION => {
                let Some(passive) = chunk.read_bool() else {
                    return false;
                };
                let Some(open_away) = chunk.read_bool() else {
                    return false;
                };
                let Some(reverse) = chunk.read_bool() else {
                    return false;
                };
                let Some(max_angle) = chunk.read_f32() else {
                    return false;
                };
                let Some(open) = chunk.read_bool() else {
                    return false;
                };
                let Some(locked) = chunk.read_bool() else {
                    return false;
                };
                let Some(open_speed) = chunk.read_f32() else {
                    return false;
                };
                let Some(close_speed) = chunk.read_f32() else {
                    return false;
                };
                let Some(open_sound) = chunk.read_fixed::<16>() else {
                    return false;
                };
                let Some(close_sound) = chunk.read_fixed::<16>() else {
                    return false;
                };
                let Some(lock_sound) = chunk.read_fixed::<16>() else {
                    return false;
                };
                let Some(in_omni_sector) = chunk.read_bool() else {
                    return false;
                };
                self.passive = passive;
                self.open_away = open_away;
                self.reverse = reverse;
                self.max_angle = max_angle;
                self.open = open;
                self.locked = locked;
                self.open_speed = open_speed;
                self.close_speed = close_speed;
                self.open_sound = open_sound;
                self.close_sound = close_sound;
                self.lock_sound = lock_sound;
                self.in_omni_sector = in_omni_sector;
            }
            7 => {
                let Some(passive) = chunk.read_bool() else {
                    return false;
                };
                let Some(open_away) = chunk.read_bool() else {
                    return false;
                };
                let Some(reverse) = chunk.read_bool() else {
                    return false;
                };
                let Some(max_angle) = chunk.read_f32() else {
                    return false;
                };
                let Some(open) = chunk.read_bool() else {
                    return false;
                };
                let Some(locked) = chunk.read_bool() else {
                    return false;
                };
                let Some(open_speed) = chunk.read_f32() else {
                    return false;
                };
                let Some(close_speed) = chunk.read_f32() else {
                    return false;
                };
                let Some(open_sound) = chunk.read_fixed::<16>() else {
                    return false;
                };
                let Some(close_sound) = chunk.read_fixed::<16>() else {
                    return false;
                };
                let Some(lock_sound) = chunk.read_fixed::<16>() else {
                    return false;
                };
                self.passive = passive;
                self.open_away = open_away;
                self.reverse = reverse;
                self.max_angle = max_angle;
                self.open = open;
                self.locked = locked;
                self.open_speed = open_speed;
                self.close_speed = close_speed;
                self.open_sound = open_sound;
                self.close_sound = close_sound;
                self.lock_sound = lock_sound;
            }
            6 => {
                let Some(open_away) = chunk.read_bool() else {
                    return false;
                };
                let Some(reverse) = chunk.read_bool() else {
                    return false;
                };
                let Some(max_angle) = chunk.read_f32() else {
                    return false;
                };
                let Some(open) = chunk.read_bool() else {
                    return false;
                };
                let Some(locked) = chunk.read_bool() else {
                    return false;
                };
                let Some(open_speed) = chunk.read_f32() else {
                    return false;
                };
                let Some(close_speed) = chunk.read_f32() else {
                    return false;
                };
                let Some(open_sound) = chunk.read_fixed::<16>() else {
                    return false;
                };
                let Some(close_sound) = chunk.read_fixed::<16>() else {
                    return false;
                };
                let Some(lock_sound) = chunk.read_fixed::<16>() else {
                    return false;
                };
                self.open_away = open_away;
                self.reverse = reverse;
                self.max_angle = max_angle;
                self.open = open;
                self.locked = locked;
                self.open_speed = open_speed;
                self.close_speed = close_speed;
                self.open_sound = open_sound;
                self.close_sound = close_sound;
                self.lock_sound = lock_sound;
            }
            5 => {
                let Some(reverse) = chunk.read_bool() else {
                    return false;
                };
                let Some(max_angle) = chunk.read_f32() else {
                    return false;
                };
                let Some(open) = chunk.read_bool() else {
                    return false;
                };
                let Some(locked) = chunk.read_bool() else {
                    return false;
                };
                let Some(open_speed) = chunk.read_f32() else {
                    return false;
                };
                let Some(close_speed) = chunk.read_f32() else {
                    return false;
                };
                let Some(open_sound) = chunk.read_fixed::<16>() else {
                    return false;
                };
                let Some(close_sound) = chunk.read_fixed::<16>() else {
                    return false;
                };
                let Some(lock_sound) = chunk.read_fixed::<16>() else {
                    return false;
                };
                self.reverse = reverse;
                self.max_angle = max_angle;
                self.open = open;
                self.locked = locked;
                self.open_speed = open_speed;
                self.close_speed = close_speed;
                self.open_sound = open_sound;
                self.close_sound = close_sound;
                self.lock_sound = lock_sound;
            }
            _ => {}
        }
        true
    }

    /// `C_door::SaveGameGetSize` (`0x0043b4f0`, RVA `0x3b4f0`, `C_door.cpp:510`).
    pub fn save_game_get_size(&self) -> usize {
        ACTOR_SAVEGAME_SIZE + DOOR_SAVEGAME_SIZE
    }

    /// `C_door::SaveGameSave` (`0x0043b500`, RVA `0x3b500`, `C_door.cpp:517`).
    pub fn save_game_save(&self, buf: &mut [u8], cursor: &mut usize) -> bool {
        let frame_on = self.frame.as_ref().is_some_and(|f| f.on);
        if !self.base.save_game_header(frame_on, buf, cursor) {
            return false;
        }
        let off = *cursor;
        if buf.len() < off.saturating_add(DOOR_SAVEGAME_SIZE) {
            return false;
        }
        let ok = write_le_u8(buf, off, DOOR_SAVEGAME_VERSION)
            && write_le_u8(buf, off + 1, self.state as u8)
            && write_le_f32(buf, off + 2, self.angle)
            && write_le_u32(buf, off + 6, self.door_flags)
            && write_le_u8(buf, off + 10, u8::from(self.reverse))
            && write_le_u8(buf, off + 11, u8::from(self.locked));
        if ok {
            *cursor += DOOR_SAVEGAME_SIZE;
        }
        ok
    }

    /// `C_door::SaveGameLoad` (`0x0043b560`, RVA `0x3b560`, `C_door.cpp:536`).
    pub fn save_game_load(&mut self, buf: &[u8], cursor: &mut usize, env: &mut DoorEnv) -> bool {
        if !self.base.load_game_header(
            self.frame.as_mut(),
            buf,
            cursor,
            &mut env.act_state_changed,
        ) {
            return false;
        }
        let off = *cursor;
        if buf.len() < off.saturating_add(DOOR_SAVEGAME_SIZE) {
            return false;
        }
        let Some(ver) = read_le_u8(buf, off) else {
            return false;
        };
        if ver != DOOR_SAVEGAME_VERSION {
            return false;
        }
        let Some(state_b) = read_le_u8(buf, off + 1) else {
            return false;
        };
        let Some(angle) = read_le_f32(buf, off + 2) else {
            return false;
        };
        let Some(door_flags) = read_le_u32(buf, off + 6) else {
            return false;
        };
        let Some(reverse) = read_le_u8(buf, off + 10) else {
            return false;
        };
        let Some(locked) = read_le_u8(buf, off + 11) else {
            return false;
        };
        self.angle = angle;
        self.door_flags = door_flags;
        self.state = DoorState::from_u8(state_b);
        self.reverse = reverse != 0;
        self.locked = locked != 0;
        *cursor += DOOR_SAVEGAME_SIZE;

        // Exact VC6/PS2 quirk: closed/closing doors get USING_ACTION_USE_SWITCH on SaveGameLoad.
        if (self.door_flags & DOORF_NO_USE) == 0 {
            match self.state {
                DoorState::Open | DoorState::Opening => {
                    self.using_object.ammo_loaded = USING_ACTION_CLOSE_DOOR;
                }
                DoorState::Closed | DoorState::Closing => {
                    self.using_object.ammo_loaded = USING_ACTION_USE_SWITCH;
                }
            }
        }
        self.turn_frame(env);
        if (self.door_flags & DOORF_USING) != 0 {
            env.using_added.push(self.base.id);
        } else {
            env.using_removed.push(self.base.id);
        }
        true
    }

    /// `C_door::ChangeState` (`0x0043bcc0`, RVA `0x3bcc0`, `C_door.cpp:603`).
    pub fn change_state(&mut self, env: &mut DoorEnv) {
        if self.base.act_state == ACTSTATE_NONE && (self.door_flags & DOORF_NO_COLL) == 0 {
            env.dyn_erased.push(self.base.id);
        }
    }
}

// ============================================================================
// Unit Tests (covering all 37 ported functions)
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;

    fn make_dog_frame() -> SimpleFrame {
        let mut root = SimpleFrame {
            id: 100,
            name: "dog_root".to_string(),
            frame_type: FRAME_MODEL,
            pos: Vec3::new(1.0, 0.0, 2.0),
            ..SimpleFrame::default()
        };
        root.set_pos(Vec3::new(1.0, 0.0, 2.0));
        root.children.push(SimpleFrame {
            id: 101,
            name: "mesh".to_string(),
            frame_type: FRAME_VISUAL,
            vis_flags: VISF_PROJECTOR | 0x1,
            ..SimpleFrame::default()
        });
        root.children.push(SimpleFrame {
            id: 102,
            name: "notify".to_string(),
            frame_type: FRAME_DUMMY,
            ..SimpleFrame::default()
        });
        root.children.push(SimpleFrame {
            id: 103,
            name: "base".to_string(),
            frame_type: FRAME_DUMMY,
            ..SimpleFrame::default()
        });
        root.children.push(SimpleFrame {
            id: 104,
            name: "body".to_string(),
            frame_type: FRAME_DUMMY,
            ..SimpleFrame::default()
        });
        root.children.push(SimpleFrame {
            id: 105,
            name: "f".to_string(),
            frame_type: FRAME_DUMMY,
            ..SimpleFrame::default()
        });
        for (idx, paw) in ["v", "p", "n", "j"].iter().enumerate() {
            let mut paw_frm = SimpleFrame {
                id: 110 + idx as u32,
                name: (*paw).to_string(),
                frame_type: FRAME_DUMMY,
                ..SimpleFrame::default()
            };
            paw_frm.set_pos(Vec3::new(1.0 + idx as f32, 0.1, 2.0));
            root.children.push(paw_frm);
        }
        root
    }

    fn make_dog_web() -> DogWebPath {
        DogWebPath {
            nodes: vec![
                DogWebNode {
                    pos: Vec3::new(1.0, 0.0, 2.0),
                    flags: WEBF_WALK_AREA,
                    conns: vec![DogWebConn {
                        node: 1,
                        flags: WEBF_WALK_AREA,
                        distance: 5.0,
                    }],
                },
                DogWebNode {
                    pos: Vec3::new(6.0, 0.0, 2.0),
                    flags: WEBF_WALK_AREA,
                    conns: vec![DogWebConn {
                        node: 0,
                        flags: WEBF_WALK_AREA,
                        distance: 5.0,
                    }],
                },
            ],
        }
    }

    // ---- C_dog tests (14 functions) ----

    #[test]
    fn dog_save_and_load_data_roundtrip() {
        let mut src = DogActor::new(10);
        src.walk_speed = 1.75;
        src.run_speed = 6.25;
        src.acceleration = 3.5;
        src.max_energy = 150.0;
        src.sound_ids = [11, 22, 33, 44, 55];
        src.damage = 55.0;
        src.attack_range = 25.0;
        src.aggressive = false;

        let mut chunk = ChunkBuffer::new();
        assert!(src.save_data(&mut chunk));
        assert_eq!(chunk.bytes.len(), 46);
        assert_eq!(chunk.bytes[0], DOG_DATA_VERSION);

        let mut dst = DogActor::new(11);
        assert!(dst.load_data(&mut chunk));
        assert_eq!(dst.walk_speed, 1.75);
        assert_eq!(dst.run_speed, 6.25);
        assert_eq!(dst.acceleration, 3.5);
        assert_eq!(dst.max_energy, 150.0);
        assert_eq!(dst.sound_ids, [11, 22, 33, 44, 55]);
        assert_eq!(dst.damage, 55.0);
        assert_eq!(dst.attack_range, 25.0);
        assert!(!dst.aggressive);
    }

    #[test]
    fn dog_duplicate_from_copies_config_fields() {
        let mut src = DogActor::new(1);
        src.walk_speed = 2.0;
        src.run_speed = 7.0;
        src.acceleration = 5.0;
        src.max_energy = 180.0;
        src.sound_ids = [1, 2, 3, 4, 5];
        src.damage = 60.0;
        src.attack_range = 30.0;
        src.aggressive = false;
        src.energy = 10.0; // runtime field not copied

        let mut dst = DogActor::new(2);
        dst.energy = 99.0;
        dst.duplicate_from(&src);
        assert_eq!(dst.walk_speed, 2.0);
        assert_eq!(dst.run_speed, 7.0);
        assert_eq!(dst.acceleration, 5.0);
        assert_eq!(dst.max_energy, 180.0);
        assert_eq!(dst.sound_ids, [1, 2, 3, 4, 5]);
        assert_eq!(dst.damage, 60.0);
        assert_eq!(dst.attack_range, 30.0);
        assert!(!dst.aggressive);
        assert_eq!(dst.energy, 99.0);
    }

    #[test]
    fn dog_game_init_and_game_done() {
        let mut dog = DogActor::new(3);
        dog.frame = Some(make_dog_frame());
        let mut env = DogEnv {
            web_path: make_dog_web(),
            line_v_hit: Some((Vec3::new(1.0, 0.25, 2.0), Vec3::UNIT_Y)),
            ..DogEnv::default()
        };

        dog.game_init(&mut env);
        assert_eq!(dog.state, DogState::Idle);
        assert!(dog.ticks_anim);
        assert_eq!(dog.node, Some(0));
        assert_eq!(dog.energy, dog.max_energy);
        assert_eq!(env.dyn_inserted.len(), 2);
        assert_eq!(env.dyn_inserted[0].coll_type, DYNCOLL_SPHERE);
        assert_eq!(
            env.dyn_inserted[0].flags,
            DYNCOLLF_DOG_PUMPER | DYNCOLLF_UPPER
        );
        assert_eq!(env.dyn_inserted[1].coll_type, DYNCOLL_OBB);
        assert_eq!(
            env.dyn_inserted[1].flags,
            DYNCOLLF_DOG_PUMPER | DYNCOLLF_LOWER
        );
        assert_eq!(dog.base.pos.y, 0.25);
        assert_eq!(dog.blood_drops, 0);
        assert!(!dog.bloody_paws);
        assert_eq!(dog.track_steps, 10);
        assert!(dog.looks_for_enemy);
        assert_eq!(env.lightness_added.len(), 1);
        if let Some(ref f) = dog.frame {
            if let Some(vis) = f.find_child("mesh") {
                assert_eq!(vis.vis_flags & VISF_PROJECTOR, 0);
            }
            if let Some(n) = f.find_child("notify") {
                assert!(n.has_callback);
                assert_eq!(n.callback_mask, CBM_ANIMNOTE);
            }
        }

        // Scale down head then verify GameDone restores it and cleans up.
        if let Some(ref mut f) = dog.frame {
            if let Some(head) = f.find_child_mut("f") {
                head.scale = Vec3::new(0.01, 0.01, 0.01);
            }
        }
        dog.game_done(&mut env);
        assert_eq!(env.dyn_erased, 2);
        assert!(dog.colls[0].is_none() && dog.colls[1].is_none());
        assert!(dog.sounds.iter().all(Option::is_none));
        if let Some(ref f) = dog.frame {
            if let Some(n) = f.find_child("notify") {
                assert!(!n.has_callback);
            }
            if let Some(head) = f.find_child("f") {
                assert_eq!(head.scale, Vec3::ONE);
            }
        }
    }

    #[test]
    fn dog_hit_shot_and_explosion_lose_head() {
        let mut dog = DogActor::new(4);
        dog.frame = Some(make_dog_frame());
        let mut env = DogEnv {
            web_path: make_dog_web(),
            player: Some(DogEnemySnapshot {
                actor_id: 99,
                pos: Vec3::new(5.0, 0.0, 2.0),
                in_car: false,
                dead: false,
            }),
            ..DogEnv::default()
        };
        dog.game_init(&mut env);
        dog.anim_machine.ext_on = true;

        let shot = HitEvent {
            hit_type: HIT_SHOT,
            v1: Vec3::UNIT_X,
            v2: Vec3::new(1.0, 0.5, 2.0),
            v3: Vec3::ZERO,
            damage: 30.0,
            attacker_id: Some(99),
            attacker_type: ACTOR_ENTITY,
            ..HitEvent::default()
        };
        assert!(dog.hit(&shot, &mut env));
        assert!(!dog.anim_machine.ext_on);
        assert_eq!(dog.state, DogState::Hit);
        assert_eq!(dog.enemy_id, Some(99));
        assert_eq!(env.entity_hit_infos.len(), 1);
        assert_eq!(env.blood_drops.len(), 1);
        assert!(dog.sounds[3].as_ref().is_some_and(|s| s.playing));

        let blast = HitEvent {
            hit_type: HIT_EXPLOSION,
            v1: Vec3::UNIT_Z,
            v2: Vec3::new(1.0, 0.5, 2.0),
            v3: Vec3::ZERO,
            damage: 100.0,
            attacker_id: Some(99),
            attacker_type: ACTOR_PLAYER,
            ..HitEvent::default()
        };
        assert!(dog.hit(&blast, &mut env));
        assert_eq!(dog.state, DogState::Death);
        assert_eq!(env.dropped_heads.len(), 1);
        assert_eq!(env.dropped_heads[0].item_id, GAMEITEM_DOG_HEAD);
        assert_eq!(env.dropped_heads[0].model_file, "hlavapsa.I3D");
        assert_eq!(env.dropped_heads[0].velocity, Vec3::new(0.0, 0.0, 5.0));
        if let Some(ref f) = dog.frame {
            if let Some(head) = f.find_child("f") {
                assert_eq!(head.scale, Vec3::new(0.01, 0.01, 0.01));
            }
        }
    }

    #[test]
    fn dog_ai_chase_bite_sit_and_death_transitions() {
        let mut dog = DogActor::new(5);
        dog.frame = Some(make_dog_frame());
        let mut env = DogEnv {
            web_path: make_dog_web(),
            player: Some(DogEnemySnapshot {
                actor_id: 77,
                pos: Vec3::new(1.5, 0.0, 2.0),
                in_car: false,
                dead: false,
            }),
            forced_rnd_ints: vec![1, 1],
            ..DogEnv::default()
        };
        dog.game_init(&mut env);
        dog.state = DogState::Chase;
        dog.enemy_id = Some(77);
        dog.goal = Vec3::new(1.5, 0.0, 2.0);

        // Close to player and unblocked -> FaceEnemy.
        dog.ai(50, &mut env);
        assert_eq!(dog.state, DogState::FaceEnemy);

        // Turn towards goal -> Bite and damage player.
        dog.move_dir = Vec3::UNIT_X;
        dog.ai(50, &mut env);
        assert_eq!(dog.state, DogState::Bite);
        assert_eq!(dog.anim, DOGANIM_ATTACK);
        assert_eq!(env.enemy_bite_hits.len(), 1);
        assert_eq!(env.enemy_bite_hits[0].1, HIT_DOG_BITE);

        // Player dies -> Bite finishes -> Sit.
        if let Some(ref mut p) = env.player {
            p.dead = true;
        }
        dog.anim_machine.anim_time = 800;
        dog.anim_machine.anim_length = 1000;
        dog.ai(50, &mut env);
        assert_eq!(dog.state, DogState::Sit);

        // Death anim ends -> Death() & ACTSTATE_NONE.
        dog.state = DogState::Death;
        dog.anim_machine.anim_time = 1000;
        dog.anim_machine.anim_length = 1000;
        dog.ai(50, &mut env);
        assert_eq!(dog.base.act_state, ACTSTATE_NONE);
        assert!(dog.colls[0].is_none());
        assert_eq!(env.lightness_deleted.len(), 1);
    }

    #[test]
    fn dog_update_grounds_updates_colls_and_bleeds() {
        let mut dog = DogActor::new(6);
        dog.frame = Some(make_dog_frame());
        let mut env = DogEnv {
            web_path: make_dog_web(),
            line_v_hit: Some((Vec3::new(2.0, 0.5, 3.0), Vec3::new(0.0, 1.0, 0.0))),
            ..DogEnv::default()
        };
        dog.game_init(&mut env);
        dog.energy = 20.0; // below max_energy / 3.0
        dog.state = DogState::Walk;
        dog.looks_for_enemy = false;

        dog.update(2100, &mut env);
        assert_eq!(dog.base.pos, Vec3::new(2.0, 0.5, 3.0));
        assert!(env.dyn_updated >= 2);
        assert_eq!(env.scene_sector_updates, 1);
        assert_eq!(env.blood_drops.len(), 1);
        assert_eq!(env.blood_drops[0].scale, 1.0);
        assert!(dog.path.as_ref().is_some_and(|p| p.update_count == 1));
    }

    #[test]
    fn dog_notify_callback_handles_steps_bloody_paws_and_bark() {
        let mut dog = DogActor::new(7);
        dog.frame = Some(make_dog_frame());
        let mut env = DogEnv {
            web_path: make_dog_web(),
            camera_world_pos: Vec3::new(2.0, 0.0, 2.0),
            ..DogEnv::default()
        };
        dog.game_init(&mut env);
        dog.cb_coll_tester(None); // track_steps == 10 -> sets bloody_paws = true
        assert!(dog.is_bloody_paws());

        let notify = SimpleFrame {
            id: 102,
            name: "notify".to_string(),
            frame_type: FRAME_DUMMY,
            ..SimpleFrame::default()
        };
        assert_eq!(
            dog_notify_callback(
                Some(&notify),
                Some(&mut dog),
                CBM_ANIMNOTE,
                DOG_NOTE_STEP_1,
                0,
                &mut env
            ),
            0
        );
        assert_eq!(env.track_effects.len(), 1);
        assert_eq!(env.track_effects[0].texture, TRACK_TEXTURE_PAW);
        assert_eq!(dog.track_steps, 9);
        assert!(dog.sounds[0].as_ref().is_some_and(|s| s.playing));

        assert_eq!(
            dog_notify_callback(
                Some(&notify),
                Some(&mut dog),
                CBM_ANIMNOTE,
                DOG_NOTE_BARK,
                0,
                &mut env
            ),
            0
        );
        assert!(dog.sounds[2].as_ref().is_some_and(|s| s.playing && !s.looping));

        // Beyond sqrt(350) distance -> ignored.
        env.camera_world_pos = Vec3::new(50.0, 0.0, 0.0);
        let prev_tracks = env.track_effects.len();
        dog_notify_callback(
            Some(&notify),
            Some(&mut dog),
            CBM_ANIMNOTE,
            DOG_NOTE_STEP_2,
            0,
            &mut env,
        );
        assert_eq!(env.track_effects.len(), prev_tracks);
    }

    #[test]
    fn dog_save_game_size_save_and_load_roundtrip() {
        let mut dog = DogActor::new(8);
        dog.frame = Some(make_dog_frame());
        let mut env = DogEnv {
            web_path: make_dog_web(),
            player: Some(DogEnemySnapshot {
                actor_id: 50,
                pos: Vec3::new(3.0, 0.0, 4.0),
                in_car: false,
                dead: false,
            }),
            ..DogEnv::default()
        };
        dog.game_init(&mut env);
        dog.base.number = 42;
        dog.base.pos = Vec3::new(2.5, 0.0, 3.5);
        dog.goal = Vec3::new(3.0, 0.0, 4.0);
        dog.energy = 65.0;
        dog.state = DogState::Chase;
        dog.anim = DOGANIM_RUN;
        dog.anim_machine.anim_time = 1200;
        dog.anim_machine.anim_length = 1000; // >1.0 clamps to 0.999
        dog.node = Some(1);
        dog.last_node = Some(0);

        assert_eq!(dog.save_game_get_size(), ACTOR_SAVEGAME_SIZE + DOG_SAVEGAME_SIZE);
        let mut buf = vec![0u8; dog.save_game_get_size()];
        let mut cursor = 0usize;
        assert!(dog.save_game_save(&mut buf, &mut cursor));
        // Exact VC6 behavior: cursor advances only past C_actor's header.
        assert_eq!(cursor, ACTOR_SAVEGAME_SIZE);

        let mut loaded = DogActor::new(9);
        loaded.frame = Some(make_dog_frame());
        let mut load_cursor = 0usize;
        assert!(loaded.save_game_load(&buf, &mut load_cursor, &mut env));
        assert_eq!(load_cursor, ACTOR_SAVEGAME_SIZE);
        assert_eq!(loaded.base.number, 42);
        assert_eq!(loaded.base.pos, Vec3::new(2.5, 0.0, 3.5));
        assert_eq!(loaded.energy, 65.0);
        assert_eq!(loaded.state, DogState::Chase);
        assert_eq!(loaded.node, Some(1));
        assert_eq!(loaded.last_node, Some(0));
        assert_eq!(loaded.enemy_id, Some(50));
        assert!((loaded.anim_machine.start - 0.999).abs() < 1.0e-5);
    }

    #[test]
    fn dog_collision_and_cb_coll_tester() {
        let mut dog = DogActor::new(12);
        dog.frame = Some(make_dog_frame());
        let mut env = DogEnv::default();
        dog.game_init(&mut env);

        let human_coll = CollisionEvent {
            actor_id: 1,
            actor_type: ACTOR_HUMAN,
            ..CollisionEvent::default()
        };
        assert!(!dog.collision(&human_coll, &mut env));

        dog.energy = 120.0;
        let car_coll = CollisionEvent {
            actor_id: 2,
            actor_type: ACTOR_CAR,
            ..CollisionEvent::default()
        };
        assert!(dog.collision(&car_coll, &mut env));
        assert_eq!(dog.energy, 20.0);
        assert_eq!(dog.state, DogState::Hit);
        assert!(dog.sounds[3].as_ref().is_some_and(|s| s.playing));

        let train_coll = CollisionEvent {
            actor_id: 3,
            actor_type: ACTOR_RAILWAY,
            ..CollisionEvent::default()
        };
        assert!(dog.collision(&train_coll, &mut env));
        assert_eq!(dog.state, DogState::Death);

        dog.track_steps = 0;
        dog.bloody_paws = false;
        dog.cb_coll_tester(None);
        assert_eq!(dog.track_steps, 10);
        assert_eq!(dog.track_steps_max, 10);
        assert!(!dog.bloody_paws);

        dog.track_steps = 6;
        dog.cb_coll_tester(None);
        assert!(dog.bloody_paws);
        assert_eq!(dog.track_steps_max, 6);
    }

    // ---- C_dyn_object tests (13 functions) ----

    fn make_dyn_model_with_dummies() -> SimpleFrame {
        let mut root = SimpleFrame {
            id: 200,
            name: "crate_dyn".to_string(),
            frame_type: FRAME_MODEL,
            pos: Vec3::new(0.0, 2.0, 0.0),
            scale: Vec3::ONE,
            bvol: BVolume {
                bbox: BBox {
                    min: Vec3::new(-0.5, -0.5, -0.5),
                    max: Vec3::new(0.5, 0.5, 0.5),
                },
                bsphere: BSphere {
                    pos: Vec3::ZERO,
                    radius: 0.866_025_4,
                },
            },
            ..SimpleFrame::default()
        };
        root.set_pos(Vec3::new(0.0, 2.0, 0.0));
        root.children.push(SimpleFrame {
            id: 201,
            name: "col_box".to_string(),
            frame_type: FRAME_DUMMY,
            property: "dynB".to_string(),
            parent_id: Some(200),
            scale: Vec3::new(2.0, 2.0, 2.0),
            dummy_bbox: BBox {
                min: Vec3::new(-0.5, -0.5, -0.5),
                max: Vec3::new(0.5, 0.5, 0.5),
            },
            ..SimpleFrame::default()
        });
        root
    }

    #[test]
    fn dyn_init_cb_enum_coll_and_game_init() {
        let mut obj = DynObjectActor::new(20);
        let mut env = DynEnv::default();

        // Rejects non-MODEL frames.
        let bad_frm = SimpleFrame {
            frame_type: FRAME_DUMMY,
            ..SimpleFrame::default()
        };
        assert!(!obj.init(Some(bad_frm), &mut env));

        assert!(obj.init(Some(make_dyn_model_with_dummies()), &mut env));
        assert_eq!(obj.density, 50.0);
        assert_eq!(obj.restitution, 0.6);
        assert_eq!(obj.friction, 0.4);
        assert_eq!(obj.side_friction, 2.5);
        assert!((obj.mass - 50.0).abs() < 1.0e-4);

        obj.game_init(&mut env);
        assert!(!obj.awake);
        assert_eq!(obj.ring_count, 0);
        assert_eq!(obj.coll.coll_type, DYNCOLL_OBB);
        assert_eq!(obj.coll.flags, DYNCOLLF_PHTHING);
        assert_eq!(obj.coll.bbox.max, Vec3::ONE);
        assert_eq!(env.dyn_inserted.len(), 1);

        // Explicitly exercise dynA and dynS branches of cbEnumColl.
        let dyn_a = SimpleFrame {
            id: 202,
            frame_type: FRAME_DUMMY,
            property: "dyna".to_string(),
            parent_id: Some(200),
            ..SimpleFrame::default()
        };
        assert_eq!(DynObjectActor::cb_enum_coll(&mut obj, &dyn_a, &mut env), I3DENUMRET_OK);
        assert_eq!(obj.coll.coll_type, DYNCOLL_DYNA);

        let dyn_s = SimpleFrame {
            id: 203,
            frame_type: FRAME_DUMMY,
            property: "dynS".to_string(),
            parent_id: Some(200),
            scale: Vec3::new(1.0, 2.0, 1.0),
            dummy_bbox: BBox {
                min: Vec3::new(-0.5, -0.5, -0.5),
                max: Vec3::new(0.5, 0.5, 0.5),
            },
            ..SimpleFrame::default()
        };
        assert_eq!(DynObjectActor::cb_enum_coll(&mut obj, &dyn_s, &mut env), I3DENUMRET_OK);
        assert_eq!(obj.coll.coll_type, DYNCOLL_DYNS);
        assert!((obj.coll.bsphere.radius - 1.0).abs() < 1.0e-5);
    }

    #[test]
    fn dyn_save_and_load_data_roundtrip() {
        let mut src = DynObjectActor::new(21);
        src.density = 80.0;
        src.friction = 0.7;
        src.side_friction = 3.2;
        src.restitution = 0.25;
        src.is_cylinder = true;

        let mut chunk = ChunkBuffer::new();
        assert!(src.save_data(&mut chunk));
        assert_eq!(chunk.bytes.len(), 24);

        let mut dst = DynObjectActor::new(22);
        assert!(dst.load_data(&mut chunk));
        assert_eq!(dst.density, 80.0);
        assert_eq!(dst.friction, 0.7);
        assert_eq!(dst.side_friction, 3.2);
        assert_eq!(dst.restitution, 0.25);
        assert!(dst.is_cylinder);

        // Wrong version returns false.
        let mut bad = ChunkBuffer::new();
        bad.write_i32(0x10);
        assert!(!dst.load_data(&mut bad));
    }

    #[test]
    fn dyn_collision_and_hit_apply_forces_and_impulses() {
        let mut obj = DynObjectActor::new(23);
        let mut env = DynEnv::default();
        assert!(obj.init(Some(make_dyn_model_with_dummies()), &mut env));
        obj.game_init(&mut env);

        let push = CollisionEvent {
            actor_id: 5,
            actor_type: ACTOR_PLAYER,
            actor_frame_id: Some(500),
            v1: Vec3::new(0.0, 2.0, -0.5),
            v2: Vec3::new(0.0, 0.0, 3.0),
            v3: Vec3::ZERO,
            force: 0.0,
        };
        assert!(!obj.collision(&push, &mut env));
        assert!(obj.awake);
        assert_eq!(obj.last_collider_frame, Some(500));
        assert!((obj.force_sum.z - 100.0).abs() < 1.0e-4);

        // Car collision delivers ExternalImpuls.
        let car_hit = CollisionEvent {
            actor_id: 6,
            actor_type: ACTOR_CAR,
            actor_frame_id: None,
            v1: Vec3::new(0.0, 2.0, 0.0),
            v2: Vec3::new(10.0, 0.0, 0.0),
            v3: Vec3::ZERO,
            force: 0.0,
        };
        assert!(!obj.collision(&car_hit, &mut env));
        assert!(obj.parts[obj.cur_part].velocity.x > 0.0);

        // Shot and explosion hits apply impulses along -v3 / -v1 (ExternalImpuls adds +(1+r)*imp/m).
        let prev_vz = obj.parts[obj.cur_part].velocity.z;
        let shot = HitEvent {
            hit_type: HIT_SHOT,
            v1: Vec3::UNIT_Z,
            v2: Vec3::new(0.0, 2.0, 0.0),
            v3: Vec3::new(0.0, 0.0, 5.0),
            damage: 20.0,
            ..HitEvent::default()
        };
        assert!(obj.hit(&shot, &mut env));
        assert!(obj.parts[obj.cur_part].velocity.z < prev_vz);

        let prev_vx = obj.parts[obj.cur_part].velocity.x;
        let blast = HitEvent {
            hit_type: HIT_EXPLOSION,
            v1: Vec3::new(4.0, 0.0, 0.0),
            v2: Vec3::new(0.0, 2.0, 0.0),
            v3: Vec3::ZERO,
            damage: 50.0,
            ..HitEvent::default()
        };
        assert!(obj.hit(&blast, &mut env));
        assert!(obj.parts[obj.cur_part].velocity.x < prev_vx);
    }

    #[test]
    fn dyn_ai_integrates_gravity_bounces_and_sleeps_on_fall() {
        let mut obj = DynObjectActor::new(24);
        let mut env = DynEnv::default();
        assert!(obj.init(Some(make_dyn_model_with_dummies()), &mut env));
        obj.game_init(&mut env);

        // Asleep -> sets inactive and returns without moving.
        obj.ai(20, &mut env);
        assert_eq!(obj.base.act_state, ACTSTATE_INACTIVE);

        // Wake with ground plane at y = 0 and step 80ms (>60ms => 2 passes).
        obj.awake = true;
        env.ground_hit = Some(DynGroundHit {
            pos: Vec3::ZERO,
            normal: Vec3::UNIT_Y,
            flags: 0,
            owner_id: None,
            owner_type: 0,
        });
        obj.ai(80, &mut env);
        assert!(obj.parts[obj.cur_part].pose.pos.y < 2.0);
        assert!(env.dyn_updated >= 1);

        // Falling faster than -25 m/s puts object to ACTSTATE_NONE and asleep.
        obj.parts[obj.cur_part].velocity = Vec3::new(0.0, -30.0, 0.0);
        obj.ai(16, &mut env);
        assert!(!obj.awake);
        assert_eq!(obj.base.act_state, ACTSTATE_NONE);
    }

    #[test]
    fn dyn_cutscene_add_record_getters_and_play_step() {
        let mut obj = DynObjectActor::new(25);
        let mut env = DynEnv::default();
        assert!(obj.init(Some(make_dyn_model_with_dummies()), &mut env));

        assert!(obj.add_to_cutscene(&mut env));
        assert_eq!(env.cutscene_registrations.len(), 1);
        assert_eq!(env.cutscene_registrations[0].size0, 0x28);
        assert_eq!(env.cutscene_registrations[0].size2, 0x30);

        assert_eq!(obj.get_record_pos(100), Vec3::ZERO);
        assert_eq!(obj.get_record_rot(100), Quat::ZERO);

        // First key always records.
        assert_eq!(obj.record_key(100), 1);
        // Too close in time and space -> -1.
        assert_eq!(obj.record_key(150), -1);
        // Large move (>= 0.7) -> records immediately even within 200ms.
        if let Some(ref mut f) = obj.frame {
            f.set_pos(Vec3::new(2.0, 2.0, 0.0));
        }
        assert_eq!(obj.record_key(160), 1);
        assert_eq!(obj.records.records.len(), 2);

        // PlayStep interpolates midpoint between record 0 (t=100, x=0) and record 1 (t=160, x=2).
        obj.records.cur_idx = Some(0);
        obj.records.next_idx = Some(1);
        env.cutscene_scaled_time = 130;
        obj.play_step(130, &mut env);
        if let Some(ref f) = obj.frame {
            assert!((f.pos.x - 1.0).abs() < 1.0e-4);
        }
        assert_eq!(env.scene_sector_updates, 1);
    }

    // ---- C_door tests (10 functions) ----

    #[test]
    fn door_duplicate_from_omits_passive() {
        let mut src = DoorActor::new(30);
        src.passive = true;
        src.open_away = false;
        src.reverse = true;
        src.max_angle = 1.2;
        src.open = true;
        src.locked = true;
        src.open_speed = 0.008;
        src.close_speed = 0.006;
        src.open_sound = fixed_cstr_16("metal_op.wav");
        src.close_sound = fixed_cstr_16("metal_cl.wav");
        src.lock_sound = fixed_cstr_16("metal_lo.wav");
        src.in_omni_sector = true;

        let mut dst = DoorActor::new(31);
        dst.passive = false;
        dst.duplicate_from(&src);
        assert!(!dst.passive); // explicitly NOT copied in C_door::DuplicateFrom
        assert!(!dst.open_away);
        assert!(dst.reverse);
        assert_eq!(dst.max_angle, 1.2);
        assert!(dst.open);
        assert!(dst.locked);
        assert_eq!(dst.open_speed, 0.008);
        assert_eq!(dst.close_speed, 0.006);
        assert_eq!(dst.open_sound, src.open_sound);
        assert_eq!(dst.close_sound, src.close_sound);
        assert_eq!(dst.lock_sound, src.lock_sound);
        assert!(dst.in_omni_sector);
    }

    #[test]
    fn door_hit_breaks_glass_property_only() {
        let door = DoorActor::new(32);
        let mut env = DoorEnv::default();

        let wood_hit = HitEvent {
            v1: Vec3::new(3.0, 0.0, 4.0),
            hit_frame_property: Some("wood_leaf".to_string()),
            hit_frame_name: Some("door_leaf".to_string()),
            ..HitEvent::default()
        };
        assert!(door.hit(&wood_hit, &mut env));
        assert!(env.broken_glasses.is_empty());

        let glass_hit = HitEvent {
            v1: Vec3::new(3.0, 0.0, 4.0),
            hit_frame_property: Some("door_glass_pane".to_string()),
            hit_frame_name: Some("pane01".to_string()),
            ..HitEvent::default()
        };
        assert!(door.hit(&glass_hit, &mut env));
        assert_eq!(env.broken_glasses.len(), 1);
        assert_eq!(env.broken_glasses[0].sound, "lustr1.wav");
        assert!((env.broken_glasses[0].dir.x - 0.6).abs() < 1.0e-5);
        assert!((env.broken_glasses[0].dir.z - 0.8).abs() < 1.0e-5);
    }

    #[test]
    fn door_ai_and_net_direct_open_close_cycle() {
        let mut door = DoorActor::new(33);
        let mut env = DoorEnv::default();

        // NetDirect ignores resting states.
        door.state = DoorState::Closed;
        door.net_direct(100, &mut env);
        assert_eq!(door.angle, 0.0);
        assert!(env.dyn_updated.is_empty());

        // Opening via NetDirect -> delegates to AI -> reaches Open and switches action to CLOSE.
        door.state = DoorState::Opening;
        door.net_direct(500, &mut env);
        assert_eq!(door.state, DoorState::Open);
        assert_eq!(door.angle, door.max_angle);
        assert_eq!(door.base.act_state, ACTSTATE_INACTIVE);
        assert_eq!(door.using_object.ammo_loaded, USING_ACTION_CLOSE_DOOR);
        assert_eq!(env.dyn_updated.len(), 1);

        // Closing via AI -> reaches Closed and switches action to OPEN.
        door.base.act_state = ACTSTATE_ACTIVE;
        door.state = DoorState::Closing;
        door.ai(500, &mut env);
        assert_eq!(door.state, DoorState::Closed);
        assert_eq!(door.angle, 0.0);
        assert_eq!(door.base.act_state, ACTSTATE_INACTIVE);
        assert_eq!(door.using_object.ammo_loaded, USING_ACTION_OPEN_DOOR);
    }

    #[test]
    fn door_save_and_load_data_all_versions() {
        let mut src = DoorActor::new(34);
        src.passive = true;
        src.open_away = false;
        src.reverse = true;
        src.max_angle = 2.0;
        src.open = true;
        src.locked = true;
        src.open_speed = 0.01;
        src.close_speed = 0.02;
        src.open_sound = fixed_cstr_16("op.wav");
        src.close_sound = fixed_cstr_16("cl.wav");
        src.lock_sound = fixed_cstr_16("lo.wav");
        src.in_omni_sector = true;

        let mut chunk8 = ChunkBuffer::new();
        assert!(src.save_data(&mut chunk8));
        assert_eq!(chunk8.bytes.len(), 70);

        let mut dst8 = DoorActor::new(35);
        assert!(dst8.load_data(&mut chunk8));
        assert!(dst8.passive && !dst8.open_away && dst8.reverse && dst8.in_omni_sector);
        assert_eq!(dst8.max_angle, 2.0);

        // Version 5 (no passive, no open_away, no in_omni_sector).
        let mut chunk5 = ChunkBuffer::new();
        chunk5.write_i32(5);
        chunk5.write_bool(true);
        chunk5.write_f32(1.1);
        chunk5.write_bool(true);
        chunk5.write_bool(false);
        chunk5.write_f32(0.005);
        chunk5.write_f32(0.006);
        chunk5.write_bytes(&fixed_cstr_16("v5op.wav"));
        chunk5.write_bytes(&fixed_cstr_16("v5cl.wav"));
        chunk5.write_bytes(&fixed_cstr_16("v5lo.wav"));
        let mut dst5 = DoorActor::new(36);
        dst5.passive = false;
        dst5.open_away = true;
        assert!(dst5.load_data(&mut chunk5));
        assert!(!dst5.passive && dst5.open_away && dst5.reverse && dst5.open);
        assert_eq!(dst5.max_angle, 1.1);

        // Version 6 (no passive, no in_omni_sector) & Version 7 (no in_omni_sector).
        let mut chunk6 = ChunkBuffer::new();
        chunk6.write_i32(6);
        chunk6.write_bool(false);
        chunk6.write_bool(false);
        chunk6.write_f32(1.2);
        chunk6.write_bool(false);
        chunk6.write_bool(true);
        chunk6.write_f32(0.003);
        chunk6.write_f32(0.004);
        chunk6.write_bytes(&fixed_cstr_16("v6op.wav"));
        chunk6.write_bytes(&fixed_cstr_16("v6cl.wav"));
        chunk6.write_bytes(&fixed_cstr_16("v6lo.wav"));
        let mut dst6 = DoorActor::new(37);
        assert!(dst6.load_data(&mut chunk6));
        assert!(!dst6.open_away && dst6.locked && dst6.max_angle == 1.2);

        let mut chunk7 = ChunkBuffer::new();
        chunk7.write_i32(7);
        chunk7.write_bool(true);
        chunk7.write_bool(true);
        chunk7.write_bool(true);
        chunk7.write_f32(1.3);
        chunk7.write_bool(true);
        chunk7.write_bool(true);
        chunk7.write_f32(0.007);
        chunk7.write_f32(0.008);
        chunk7.write_bytes(&fixed_cstr_16("v7op.wav"));
        chunk7.write_bytes(&fixed_cstr_16("v7cl.wav"));
        chunk7.write_bytes(&fixed_cstr_16("v7lo.wav"));
        let mut dst7 = DoorActor::new(38);
        assert!(dst7.load_data(&mut chunk7));
        assert!(dst7.passive && !dst7.in_omni_sector && dst7.max_angle == 1.3);
    }

    #[test]
    fn door_save_game_and_change_state() {
        let mut door = DoorActor::new(39);
        door.base.number = 88;
        door.state = DoorState::Closed;
        door.angle = 0.0;
        door.door_flags = DOORF_USING;
        door.reverse = true;
        door.locked = true;

        assert_eq!(door.save_game_get_size(), ACTOR_SAVEGAME_SIZE + DOOR_SAVEGAME_SIZE);
        let mut buf = vec![0u8; door.save_game_get_size()];
        let mut cursor = 0usize;
        assert!(door.save_game_save(&mut buf, &mut cursor));
        assert_eq!(cursor, ACTOR_SAVEGAME_SIZE + DOOR_SAVEGAME_SIZE);

        let mut loaded = DoorActor::new(40);
        let mut env = DoorEnv::default();
        let mut load_cursor = 0usize;
        assert!(loaded.save_game_load(&buf, &mut load_cursor, &mut env));
        assert_eq!(load_cursor, ACTOR_SAVEGAME_SIZE + DOOR_SAVEGAME_SIZE);
        assert_eq!(loaded.base.number, 88);
        assert_eq!(loaded.state, DoorState::Closed);
        assert!(loaded.reverse && loaded.locked);
        // Exact VC6 quirk: closed door gets USING_ACTION_USE_SWITCH on SaveGameLoad.
        assert_eq!(loaded.using_object.ammo_loaded, USING_ACTION_USE_SWITCH);
        assert_eq!(env.using_added, vec![40]);

        // ChangeState erases collision on ACTSTATE_NONE unless DOORF_NO_COLL is set.
        loaded.base.act_state = ACTSTATE_NONE;
        loaded.change_state(&mut env);
        assert_eq!(env.dyn_erased, vec![40]);

        loaded.door_flags |= DOORF_NO_COLL;
        loaded.change_state(&mut env);
        assert_eq!(env.dyn_erased.len(), 1);
    }
}
