#![forbid(unsafe_code)]
//! Day 2 VC6 Parity Port — Railway, Turnout, Wagon & Rail Generator (`Game.exe`).
//!
//! Faithful pure-std behavioral ports of all 30 missing VC6-matched functions across:
//! - `game/vehicles/C_railway.cpp` (15 functions):
//!   - `C_railway::Init` (`0x004868c0`, RVA `0x868c0`)
//!   - `C_railway::AI` (`0x00488140`, RVA `0x88140`)
//!   - `C_railway::Update` (`0x004894d0`, RVA `0x894d0`)
//!   - `C_railway::GameInit` (`0x0048a390`, RVA `0x8a390`)
//!   - `C_railway::GameDone` (`0x0048cfa0`, RVA `0x8cfa0`)
//!   - `C_railway::Collision` (`0x0048d530`, RVA `0x8d530`)
//!   - `C_railway::IsPossibleColl` (`0x0048d890`, RVA `0x8d890`)
//!   - `C_railway::Hit` (`0x00490b40`, RVA `0x90b40`)
//!   - `cbEnumDummies` (`0x00493a00`, RVA `0x93a00`)
//!   - `cbEnumDummiesVagons` (`0x00494590`, RVA `0x94590`)
//!   - `cbEnumDestroy` (`0x00494cc0`, RVA `0x94cc0`)
//!   - `C_railway::SaveGameSave` (`0x00496e50`, RVA `0x96e50`)
//!   - `C_railway::SaveGameLoad` (`0x00496f80`, RVA `0x96f80`)
//!   - `C_railway::GetBoundPoints2D` (`0x00498180`, RVA `0x98180`)
//!   - `C_railway::GetActorSpeed` (`0x00498a80`, RVA `0x98a80`)
//! - `game/vehicles/C_turnout.cpp` (8 functions):
//!   - `C_turnout::Init` (`0x0047c760`, RVA `0x7c760`)
//!   - `C_turnout::SaveData` (`0x004bc4a0`, RVA `0xbc4a0`)
//!   - `C_turnout::DuplicateFrom` (`0x004bc830`, RVA `0xbc830`)
//!   - `C_turnout::GameInit` (`0x004bc8c0`, RVA `0xbc8c0`)
//!   - `C_turnout::GameDone` (`0x004bcd40`, RVA `0xbcd40`)
//!   - `C_turnout::AI` (`0x004bce10`, RVA `0xbce10`)
//!   - `C_turnout::Update` (`0x004bcfe0`, RVA `0xbcfe0`)
//!   - `C_turnout::SaveGameLoad` (`0x004bd470`, RVA `0xbd470`)
//! - `game/vehicles/C_wagon.cpp` (6 functions):
//!   - `C_wagon::Init` (`0x004393a0`, RVA `0x393a0`)
//!   - `C_wagon::DuplicateFrom` (`0x00443860`, RVA `0x43860`)
//!   - `C_wagon::SaveGameSave` (`0x004f1cf0`, RVA `0xf1cf0`)
//!   - `C_wagon::AI` (`0x004f3520`, RVA `0xf3520`)
//!   - `C_wagon::Update` (`0x004f48f0`, RVA `0xf48f0`)
//!   - `C_wagon::GameInit` (`0x004f4d70`, RVA `0xf4d70`)
//! - `game/vehicles/C_rail_generator.cpp` (1 function):
//!   - `C_rail_generator::SaveData` (`0x005966a0`, RVA `0x1966a0`)

use std::collections::{BTreeMap, BTreeSet};
use std::f32::consts::{FRAC_PI_2, PI, TAU};
use std::ops::{Add, AddAssign, Mul, MulAssign, Neg, Sub, SubAssign};

// ============================================================================
// Constants (exact Game.exe / LS3DF / mafia-re VC6 values)
// ============================================================================

/// Zero-epsilon matching LS3DF `MRG_ZERO` (`ls3df.h`).
pub const MRG_ZERO: f32 = 1.0e-8;
/// Quaternion unit cosine clamp matching `I3d_math.cpp` `QUAT_ONE_LIMIT`.
const QUAT_ONE_LIMIT: f32 = 1.0 - MRG_ZERO;

/// Safety cap for hierarchy and ray-walk loops.
const MAX_WALK_STEPS: usize = 256;

// Actor types (`C_actor.h`)
pub const ACTOR_ACTOR: i32 = 1;
pub const ACTOR_PLAYER: i32 = 2;
pub const ACTOR_HUMAN: i32 = 3;
pub const ACTOR_CAR: i32 = 4;
pub const ACTOR_DETECTOR: i32 = 5;
pub const ACTOR_UNKNOWN_7: i32 = 7;
pub const ACTOR_RAILWAY: i32 = 8;
pub const ACTOR_DYN_OBJECT: i32 = 9;
pub const ACTOR_TRAFFIC_GENERATOR: i32 = 0x12;
pub const ACTOR_DON_OCAS: i32 = 0x13;
pub const ACTOR_TURNOUT: i32 = 0x18;
pub const ACTOR_ENTITY: i32 = 0x1b;
pub const ACTOR_WAGON: i32 = 0x1e;
pub const ACTOR_ACTOR_SHOT: i32 = 0x21;
pub const ACTOR_RAIL_GENERATOR: i32 = 0x26;

// Actor states (`C_actor.h`)
pub const ACTSTATE_ACTIVE: i32 = 0;
pub const ACTSTATE_INACTIVE: i32 = 1;
pub const ACTSTATE_NONE: i32 = 2;

// Hit types & body parts (`C_actor.h`, `C_human.h`)
pub const HIT_SHOT: i32 = 0;
pub const HIT_STROKE: i32 = 1;
pub const HIT_EXPLOSION: i32 = 2;
pub const HIT_PART_BODY: u32 = 5;

// Frame types (`I3d_common.h`)
pub const FRAME_NULL: u32 = 0;
pub const FRAME_VISUAL: u32 = 1;
pub const FRAME_LIGHT: u32 = 2;
pub const FRAME_CAMERA: u32 = 3;
pub const FRAME_SOUND: u32 = 4;
pub const FRAME_SECTOR: u32 = 5;
pub const FRAME_DUMMY: u32 = 6;
pub const FRAME_TARGET: u32 = 7;
pub const FRAME_MODEL: u32 = 9;

// Enum return values & flags (`I3d_common.h`)
pub const I3DENUMRET_OK: u32 = 0;
pub const I3DENUMRET_SKIPCHILDREN: u32 = 1;
pub const I3DENUMRET_CANCEL: u32 = 2;

pub const ENUMF_VISUAL: u32 = 0x1;
pub const ENUMF_LIGHT: u32 = 0x2;
pub const ENUMF_DUMMY: u32 = 0x20;
pub const ENUMF_TARGET: u32 = 0x40;
pub const ENUMF_ALL: u32 = 0xffff;

// Visual, light, sound & projector constants (`I3d_common.h`, `I3D`)
pub const I3D_VISUAL_PROJECTOR: u32 = 0x4a4f_5250;
pub const I3DSOUND_POINT: u32 = 1;
pub const I3DLIGHT_POINT: u32 = 1;
pub const I3DLIGHTMODE_VERTEX: u32 = 1;
pub const PROJECTOR_MODE_ADD_FADE: u32 = 1;

// Materials (`g_material.h`)
pub const MAT_METAL_STRUCTURE: i32 = 19;
pub const MAT_PASSENGER: i32 = 35;

// Collision types & flags (`g_colls.h`)
pub const DYNCOLL_OBB: u32 = 0x40;
pub const DYNCOLL_DYNAMIC: u32 = 0x40;
pub const DYNCOLL_SPHERE: u32 = 0x42;
pub const DYNCOLLF_LOWER: u32 = 0x1;
pub const DYNCOLLF_UPPER: u32 = 0x2;
pub const DYNCOLLF_RAIL: u32 = 0x2000;
pub const COLLHF_DYNAMIC: u32 = 0x40;
pub const COLF_ALL: u32 = 0xffff_ffff;

// Options levels (`settings.h`)
pub const OPTION_LOW: i32 = 0;
pub const OPTION_MEDIUM: i32 = 1;
pub const OPTION_HIGH: i32 = 2;

// Path web flags (`pathweb.h`)
pub const WEBF_RAIL: u16 = 0x4;
pub const WEBF_STOP: u16 = 0x8;
pub const WEBF_ONEWAY: u16 = 0x80;
pub const WEBF_SEMAPHORE: u16 = 0x800;
pub const WEBF_SEMA_SEARCHED: u16 = 0x1000;
pub const WEBF_BLOCKED: u16 = 0x4000;

// Road network index masks (`road_web.h`)
pub const NEARNODE_INDEX: u16 = 0x7fff;
pub const NEARNODE_NONE: u16 = 0xffff;

// Semaphore lights (`game.h`, `C_railway.cpp:1244`)
pub const SEMAPHORE_RED: i32 = 1;
pub const SEMAPHORE_ORANGE: i32 = 2;
pub const SEMAPHORE_GREEN: i32 = 4;
pub const RAIL_SEMAPHORE_COLORS: [i32; 10] = [
    SEMAPHORE_RED,
    SEMAPHORE_RED,
    SEMAPHORE_RED,
    SEMAPHORE_RED,
    SEMAPHORE_RED,
    SEMAPHORE_GREEN,
    SEMAPHORE_GREEN,
    SEMAPHORE_GREEN,
    SEMAPHORE_GREEN,
    SEMAPHORE_ORANGE,
];

// Using object action IDs (`g_material.h`, `tools.h`)
pub const GAMEITEM_SPECIAL_ACTION: i32 = 1;
pub const USING_ACTION_USE_SWITCH: i32 = 2002;
pub const USING_ACTION_BOARD_TRAIN: i32 = 2007;
pub const USING_ACTION_EXIT_TRAIN: i32 = 2008;
pub const USING_ACTION_BOARD_TROLLEY: i32 = 2016;
pub const USING_ACTION_EXIT_TROLLEY: i32 = 2017;

// Railway states (`C_railway.h`)
pub const RLW_DRIVE: u32 = 0;
pub const RLW_STOPPED: u32 = 1;
pub const RLW_LEAVING: u32 = 2;
pub const RLW_ENTERING: u32 = 3;
pub const RLW_DOORS_OPEN: u32 = 4;
pub const RLW_SCHEDULE: u32 = 5;
pub const RLW_DEPART: u32 = 6;
pub const RLW_OBSTACLE: u32 = 7;
pub const RLW_UNUSED: u32 = 8;
pub const RLW_STOP_SLOW: u32 = 9;
pub const RLW_SIGNAL_SLOW: u32 = 10;
pub const RLW_NO_DRIVER: u32 = 11;
pub const RLW_FOLLOW: u32 = 12;

// Railway flags (`C_railway.h`)
pub const RLWF_NODE: u32 = 1;
pub const RLWF_STOP_POINT: u32 = 2;
pub const RLWF_SEMA_POINT: u32 = 4;

// Railway visibility (`C_railway.h`)
pub const RAILVIS_SHOWN: i32 = 0;
pub const RAILVIS_TO_HIDE: i32 = 1;
pub const RAILVIS_TO_SHOW: i32 = 2;
pub const RAILVIS_HIDDEN: i32 = 3;

// Railway sound slots (`C_railway.h`)
pub const RAILSND_ENGINE: usize = 0;
pub const RAILSND_HORN: usize = 1;
pub const RAILSND_BROUSICKA: usize = 2;

// Railway dummy types (`C_railway.h`)
pub const RDUMMY_ENTRY: i32 = 0;
pub const RDUMMY_ROW: i32 = 1;
pub const RDUMMY_COLL: i32 = 2;
pub const RDUMMY_DOOR: i32 = 3;
pub const RDUMMY_GLASS: i32 = 4;

// Rail seats, doors, windows (`C_railway.h`)
pub const RSEAT_FREE: u32 = 0;
pub const RSEAT_RESERVED: u32 = 1;
pub const RSEAT_TAKEN: u32 = 2;
pub const RSEAT_NONE: u32 = 0xffff;

pub const RDOORS_CLOSED: i32 = 0;
pub const RDOORS_OPEN: i32 = 1;
pub const RDOORS_CLOSING: i32 = 2;
pub const RDOORS_OPENING: i32 = 3;

pub const RWINDOW_BROKEN: i32 = 0;
pub const RWINDOW_WHOLE: i32 = 1;
pub const RWINDOW_CRACKED: i32 = 2;

// Rail human states (`C_railway.h`)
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

// Rail human animations (`C_railway.h`)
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

// Turnout states & save/chunk constants (`C_turnout.h`)
pub const TURNOUT_RAIL1: i32 = 0;
pub const TURNOUT_RAIL2: i32 = 1;
pub const TURNOUT_TO_RAIL1: i32 = 2;
pub const TURNOUT_TO_RAIL2: i32 = 3;
pub const TURNOUT_SAVEGAME_VERSION: u8 = 2;
pub const TURNOUT_SAVEGAME_SIZE: usize = 16;
pub const TURNOUT_CHUNK_SIZE: usize = 90;

// Actor & Railway & Wagon savegame constants
pub const ACTOR_SAVEGAME_VERSION: u8 = 3;
pub const ACTOR_SAVEGAME_SIZE: usize = 13;
pub const RAILWAY_SAVEGAME_VERSION: i32 = 1;
pub const RAILWAY_SAVEGAME_PAYLOAD_SIZE: usize = 80;
pub const WAGON_SAVEGAME_VERSION: u8 = 1;
pub const WAGON_SAVEGAME_HEADER_SIZE: usize = 0x5f;
pub const WAGON_MAX_NODES: usize = 100;
pub const WAGON_STOP_TIME: u32 = 10000;
pub const RAIL_GENERATOR_CHUNK_SIZE: usize = 9;

/// Railway radar icon color (`C_railway.cpp:1866`).
pub const RAILWAY_RADAR_COLOR: u32 = 0xffff_ff00;

/// Exact impulse velocity scale used in `C_railway::Collide` (`0x41b99999`).
const RAILWAY_PED_VELOCITY_SCALE: f32 = 23.199_999;

/// Opaque simulation identifiers.
pub type ActorId = u32;
pub type FrameId = u32;
pub type CollId = u32;
pub type PersonId = u32;

// ============================================================================
// Core Math Types (`S_vector2`, `S_vector`, `S_matrix`, `S_quat`, `I3D_bvolume`)
// ============================================================================

/// 2D vector matching LS3DF `S_vector2` (`ls3df/I3D/I3d_math.h`).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Vec2 {
    pub x: f32,
    pub y: f32,
}

impl Vec2 {
    #[inline]
    pub const fn new(x: f32, y: f32) -> Self {
        Self { x, y }
    }

    #[inline]
    pub fn dot(self, rhs: Self) -> f32 {
        self.x * rhs.x + self.y * rhs.y
    }

    #[inline]
    pub fn square(self) -> f32 {
        self.x * self.x + self.y * self.y
    }

    #[inline]
    pub fn magnitude(self) -> f32 {
        self.square().sqrt()
    }

    #[inline]
    pub fn normalize(&mut self) {
        let len = self.magnitude();
        if len > MRG_ZERO {
            self.x /= len;
            self.y /= len;
        }
    }

    /// Exact `S_vector2::DistanceToLine` (`I3d_math.h:1367`).
    #[inline]
    pub fn distance_to_line(self, p: Self, dir: Self) -> f32 {
        let mut n = Self::new(-dir.y, dir.x);
        n.normalize();
        self.dot(n) - p.dot(n)
    }
}

/// 3D vector matching LS3DF `S_vector` (`ls3df/I3D/I3d_math.h`).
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

    #[inline]
    pub const fn new(x: f32, y: f32, z: f32) -> Self {
        Self { x, y, z }
    }

    #[inline]
    pub fn zero(&mut self) {
        self.x = 0.0;
        self.y = 0.0;
        self.z = 0.0;
    }

    #[inline]
    pub fn dot(self, rhs: Self) -> f32 {
        self.x * rhs.x + self.y * rhs.y + self.z * rhs.z
    }

    #[inline]
    pub fn cross(self, rhs: Self) -> Self {
        Self {
            x: self.y * rhs.z - self.z * rhs.y,
            y: self.z * rhs.x - self.x * rhs.z,
            z: self.x * rhs.y - self.y * rhs.x,
        }
    }

    #[inline]
    pub fn magnitude2(self) -> f32 {
        self.x * self.x + self.y * self.y + self.z * self.z
    }

    #[inline]
    pub fn is_null(self) -> bool {
        let sq = self.magnitude2();
        !sq.is_finite() || sq < 1.0e-16
    }

    /// Exact LS3DF `S_vector::Magnitude` (`I3d_math.h`).
    #[inline]
    pub fn magnitude(self) -> f32 {
        let sq = self.magnitude2();
        if !sq.is_finite() || sq < MRG_ZERO {
            0.0
        } else if (sq - 1.0).abs() < MRG_ZERO {
            1.0
        } else {
            sq.sqrt()
        }
    }

    /// Exact LS3DF `S_vector::Normalize` (`I3d_math.h`).
    #[inline]
    pub fn normalize(&mut self) {
        let sq = self.magnitude2();
        if !sq.is_finite() {
            *self = Self::UNIT_Y;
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
    pub fn mul_component(self, rhs: Self) -> Self {
        Self {
            x: self.x * rhs.x,
            y: self.y * rhs.y,
            z: self.z * rhs.z,
        }
    }

    /// Exact `S_vector::AngleTo` (`I3d_math.cpp`).
    #[inline]
    pub fn angle_to(self, rhs: Self) -> f32 {
        let denom = self.magnitude() * rhs.magnitude();
        if !denom.is_finite() || denom < MRG_ZERO {
            return 0.0;
        }
        let cos_val = (self.dot(rhs) / denom).clamp(-1.0, 1.0);
        if !cos_val.is_finite() {
            return 0.0;
        }
        cos_val.acos()
    }

    /// Row-vector affine product `v * m` (`S_vector::operator*(const S_matrix&)`).
    #[inline]
    pub fn mul_mat4(self, m: &Mat4) -> Self {
        Self {
            x: self.x * m.m[0][0] + self.y * m.m[1][0] + self.z * m.m[2][0] + m.m[3][0],
            y: self.x * m.m[0][1] + self.y * m.m[1][1] + self.z * m.m[2][1] + m.m[3][1],
            z: self.x * m.m[0][2] + self.y * m.m[1][2] + self.z * m.m[2][2] + m.m[3][2],
        }
    }

    /// Row-vector rotation-only product `v.RotateByMatrix(m)` (`I3d_math.cpp:904`).
    #[inline]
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

impl Neg for Vec3 {
    type Output = Self;
    #[inline]
    fn neg(self) -> Self {
        Self::new(-self.x, -self.y, -self.z)
    }
}

/// 4x4 row-major affine matrix matching LS3DF `S_matrix` (`I3d_math.h`).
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
    pub fn identity(&mut self) {
        *self = Self::IDENTITY;
    }

    #[inline]
    pub fn from_translation(pos: Vec3) -> Self {
        let mut mat = Self::IDENTITY;
        mat.m[3][0] = pos.x;
        mat.m[3][1] = pos.y;
        mat.m[3][2] = pos.z;
        mat
    }

    #[inline]
    pub fn row(&self, idx: usize) -> Vec3 {
        if idx < 4 {
            Vec3::new(self.m[idx][0], self.m[idx][1], self.m[idx][2])
        } else {
            Vec3::ZERO
        }
    }

    #[inline]
    pub fn set_row(&mut self, idx: usize, v: Vec3) {
        if idx < 4 {
            self.m[idx][0] = v.x;
            self.m[idx][1] = v.y;
            self.m[idx][2] = v.z;
        }
    }

    /// Exact `S_matrix::GetScale` (`I3d_math.cpp`): Euclidean lengths of rows 0..3.
    #[inline]
    pub fn get_scale(&self) -> Vec3 {
        Vec3::new(
            self.row(0).magnitude(),
            self.row(1).magnitude(),
            self.row(2).magnitude(),
        )
    }

    /// Exact `RotateZMatrix` (`I3d_math.cpp:94`).
    #[inline]
    pub fn rotate_z(angle: f32) -> Self {
        let mut m = Self::IDENTITY;
        let c = angle.cos();
        let s = angle.sin();
        m.m[0][0] = c;
        m.m[0][1] = s;
        m.m[1][0] = -s;
        m.m[1][1] = c;
        m
    }

    /// Exact affine product `m1 * m2` (`S_matrix::Make`, `I3d_math.cpp:277`).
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

    /// Builds an orthonormal basis whose +Z row points along `dir` (world up = +Y).
    pub fn set_dir(&mut self, dir: Vec3) {
        let z = dir.normalized();
        let up = if z.y.abs() > 0.9999 {
            Vec3::new(0.0, 0.0, if z.y > 0.0 { -1.0 } else { 1.0 })
        } else {
            Vec3::UNIT_Y
        };
        let x = up.cross(z).normalized();
        let y = z.cross(x).normalized();
        self.identity();
        self.set_row(0, x);
        self.set_row(1, y);
        self.set_row(2, z);
    }

    /// Exact LS3DF affine `S_matrix::Inverse` (`I3d_math.cpp:230`).
    pub fn inverse(&mut self, mat: &Self) -> bool {
        let m00 = mat.m[1][1] * mat.m[2][2] - mat.m[2][1] * mat.m[1][2];
        let m10 = mat.m[2][2] * mat.m[1][0] - mat.m[2][0] * mat.m[1][2];
        let m20 = mat.m[2][1] * mat.m[1][0] - mat.m[1][1] * mat.m[2][0];
        let det = mat.m[0][0] * m00 - m10 * mat.m[0][1] + m20 * mat.m[0][2];
        if !det.is_finite() || det.abs() < MRG_ZERO {
            self.identity();
            return false;
        }
        let inv_det = 1.0 / det;
        self.m[0][0] = inv_det * m00;
        self.m[0][1] = -(mat.m[2][2] * mat.m[0][1] - mat.m[2][1] * mat.m[0][2]) * inv_det;
        self.m[0][2] = (mat.m[1][2] * mat.m[0][1] - mat.m[0][2] * mat.m[1][1]) * inv_det;
        self.m[0][3] = 0.0;

        self.m[1][0] = -inv_det * m10;
        self.m[1][1] = (mat.m[0][0] * mat.m[2][2] - mat.m[0][2] * mat.m[2][0]) * inv_det;
        self.m[1][2] = -(mat.m[0][0] * mat.m[1][2] - mat.m[0][2] * mat.m[1][0]) * inv_det;
        self.m[1][3] = 0.0;

        self.m[2][0] = inv_det * m20;
        self.m[2][1] = -(mat.m[2][1] * mat.m[0][0] - mat.m[2][0] * mat.m[0][1]) * inv_det;
        self.m[2][2] = (mat.m[1][1] * mat.m[0][0] - mat.m[1][0] * mat.m[0][1]) * inv_det;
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

    /// Exact `S_matrix::Invert` (`I3d_math.h:1395`).
    #[inline]
    pub fn invert(&mut self) -> bool {
        let copy = *self;
        self.inverse(&copy)
    }

    #[inline]
    pub fn inverted(&self) -> Self {
        let mut out = Self::IDENTITY;
        out.inverse(self);
        out
    }
}

/// Quaternion matching LS3DF `S_quat` (`I3d_math.h`, `I3d_math.cpp`).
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

    /// Exact `S_quat::Make(axis, angle)` (`I3d_math.cpp:1058`).
    pub fn make(&mut self, axis: Vec3, angle: f32) {
        self.s = (angle * 0.5).cos();
        self.v = axis * (angle * 0.5).sin();
        let sq =
            self.v.x * self.v.x + self.v.y * self.v.y + self.v.z * self.v.z + self.s * self.s;
        if (sq - 1.0).abs() < MRG_ZERO {
            return;
        }
        if !sq.is_finite() || sq < MRG_ZERO {
            self.v.zero();
            self.s = 1.0;
            return;
        }
        let inv = 1.0 / sq.sqrt();
        self.v *= inv;
        self.s *= inv;
    }

    /// Exact `S_quat::RotationMatrix` (`I3d_math.cpp:989`).
    pub fn rotation_matrix(&self) -> Mat4 {
        let mut m = Mat4::IDENTITY;
        if self.s.abs() >= 1.0 {
            return m;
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
        m.m[0][0] = 1.0 - (yy + zz);
        m.m[0][1] = xy - wz;
        m.m[0][2] = xz + wy;
        m.m[1][0] = xy + wz;
        m.m[1][1] = 1.0 - (xx + zz);
        m.m[1][2] = yz - wx;
        m.m[2][0] = xz - wy;
        m.m[2][1] = yz + wx;
        m.m[2][2] = 1.0 - (xx + yy);
        m
    }

    /// Exact `S_quat::GetDir` (`I3d_math.cpp:1036`).
    pub fn get_dir(&self) -> Vec3 {
        if self.s.abs() >= 1.0 {
            return Vec3::UNIT_Z;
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

    /// Exact `S_quat::Make(const S_matrix&)` (`I3d_math.cpp:1098`).
    pub fn make_from_matrix(&mut self, m: &Mat4) {
        self.make_from_matrix_depth(m, 0);
    }

    fn make_from_matrix_depth(&mut self, m: &Mat4, depth: u32) {
        let mut scale = m.get_scale();
        if scale.x + scale.y + scale.z < MRG_ZERO {
            *self = Self::IDENTITY;
            return;
        }
        if scale.x * scale.y * scale.z < MRG_ZERO {
            if depth >= 1 {
                *self = Self::IDENTITY;
                return;
            }
            let mut mm = *m;
            if scale.x < MRG_ZERO {
                let r = m.row(1).cross(m.row(2));
                mm.set_row(0, r);
                scale.x = r.magnitude();
                if scale.x < MRG_ZERO {
                    mm.set_row(0, Vec3::UNIT_X);
                }
            }
            if scale.y < MRG_ZERO {
                let r = m.row(0).cross(m.row(2));
                mm.set_row(1, r);
                scale.y = r.magnitude();
                if scale.y < MRG_ZERO {
                    mm.set_row(1, Vec3::UNIT_Y);
                }
            }
            if scale.z < MRG_ZERO {
                let r = m.row(0).cross(m.row(1));
                mm.set_row(2, r);
                scale.z = r.magnitude();
                if scale.z < MRG_ZERO {
                    mm.set_row(2, Vec3::UNIT_Z);
                }
            }
            let scale2 = mm.get_scale();
            if scale2.x * scale2.y * scale2.z < MRG_ZERO {
                *self = Self::IDENTITY;
                return;
            }
            let mut q = Self::IDENTITY;
            q.make_from_matrix_depth(&mm, depth + 1);
            *self = q;
            return;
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
        let mut q1 = Self::IDENTITY;
        if y_axis.y.abs() >= QUAT_ONE_LIMIT {
            if y_axis.y > 0.0 {
                q1 = Self::new(1.0, 0.0, 0.0, 0.0);
            } else {
                q1 = Self::new(0.0, 0.0, 0.0, 1.0);
            }
        } else {
            let mut axis1 = Vec3::new(y_axis.z, 0.0, -y_axis.x);
            axis1.normalize();
            q1.make(-axis1, y_axis.y.clamp(-1.0, 1.0).acos());
        }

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
        let mut q2 = Self::IDENTITY;
        if d.abs() >= QUAT_ONE_LIMIT {
            let normal = y_axis.cross(d1);
            let ang = if d > 0.0 { 0.0 } else { PI };
            if normal.dot(diag) > 0.0 {
                q2.make(-y_axis, ang);
            } else {
                q2.make(y_axis, ang);
            }
        } else {
            let mut axis2 = d1.cross(d2);
            axis2.normalize();
            q2.make(-axis2, d.clamp(-1.0, 1.0).acos());
        }
        *self = q1 * q2;
    }

    /// Exact `S_quat::SetDir(dir, roll)` (`I3d_math.cpp:1199`).
    pub fn set_dir(&mut self, dir: Vec3, roll: f32) {
        let mut m = Mat4::IDENTITY;
        m.set_dir(dir);
        if roll.abs() > MRG_ZERO {
            m = Mat4::rotate_z(roll).mul_affine(&m);
        }
        self.make_from_matrix(&m);
    }

    /// Exact `S_quat::RotateByMatrix` (`I3d_math.cpp:1257`).
    #[inline]
    pub fn rotate_by_matrix(&self, m: &Mat4) -> Self {
        let mut q = Self::IDENTITY;
        q.make_from_matrix(m);
        *self * q
    }

    /// Exact `S_quat::MultiplyZXY` (`I3d_math.h:1422`, `C_wagon::Update` wheel spin).
    #[inline]
    pub fn multiply_zxy(&mut self, q: Self) {
        let s1 = self.s;
        let dot_zxy = self.v.z * q.v.z + self.v.x * q.v.x + self.v.y * q.v.y;
        self.s = self.s * q.s - dot_zxy;
        self.v = q.v * s1 + self.v * q.s + self.v.cross(q.v);
    }
}

impl Mul for Quat {
    type Output = Self;
    #[inline]
    fn mul(self, rhs: Self) -> Self {
        Self {
            s: self.s * rhs.s - self.v.dot(rhs.v),
            v: rhs.v * self.s + self.v * rhs.s + self.v.cross(rhs.v),
        }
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

/// Combined box + sphere bound volume (`I3D_bvolume`).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct BVolume {
    pub bbox: BBox,
    pub bsphere: BSphere,
}

/// Period timer matching `S_timer` (`tools.h:20`).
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

/// Moving sphere parameter bundle for `test_sphere_sphere`.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct MovingSphere {
    pub pos: Vec3,
    pub delta: Vec3,
    pub radius: f32,
}

/// Exact `g_collision::TestSphereSphere` (`g_colls.h:350`, `0x429c60`).
pub fn test_sphere_sphere(s0: MovingSphere, s1: MovingSphere) -> f32 {
    let dp = s1.pos - s0.pos;
    let dv = s1.delta - s0.delta;
    let r = s0.radius + s1.radius;
    if dp.dot(dp) <= r * r {
        return 0.0;
    }
    let a = dv.dot(dv);
    if a <= 0.0 {
        return -1.0;
    }
    let b = 2.0 * dv.dot(dp);
    let c = dp.dot(dp) - r * r;
    let disc = b * b - 4.0 * a * c;
    if disc < 0.0 {
        return disc;
    }
    let s = disc.sqrt();
    let inv = 1.0 / (2.0 * a);
    let t1 = (-b + s) * inv;
    let t2 = (-b - s) * inv;
    if t1 < t2 {
        t1
    } else {
        t2
    }
}

/// Exact C `atoi` prefix parsing on ASCII bytes (used by `cbEnumDummies`).
fn c_atoi(bytes: &[u8]) -> i32 {
    let mut i = 0usize;
    while i < bytes.len() && bytes[i].is_ascii_whitespace() {
        i += 1;
    }
    let mut neg = false;
    if i < bytes.len() {
        if bytes[i] == b'-' {
            neg = true;
            i += 1;
        } else if bytes[i] == b'+' {
            i += 1;
        }
    }
    let mut acc: i32 = 0;
    while i < bytes.len() && bytes[i].is_ascii_digit() {
        let d = (bytes[i] - b'0') as i32;
        acc = acc.wrapping_mul(10).wrapping_add(d);
        i += 1;
    }
    if neg {
        acc.wrapping_neg()
    } else {
        acc
    }
}

/// Extracts Windows path basename (`strrchr(file, '\\')`).
fn basename_win(path: &str) -> &str {
    match path.rfind('\\') {
        Some(idx) => &path[idx + 1..],
        None => path,
    }
}

/// Copies a NUL-terminated ASCII string into a fixed 32-byte buffer.
pub fn copy_fixed_str32(dst: &mut [u8; 32], src: &str) {
    dst.fill(0);
    let bytes = src.as_bytes();
    let len = bytes.len().min(31);
    dst[..len].copy_from_slice(&bytes[..len]);
}

/// Reads a NUL-terminated UTF-8/ASCII string from a fixed 32-byte buffer.
pub fn read_fixed_str32(buf: &[u8; 32]) -> String {
    let end = buf.iter().position(|&b| b == 0).unwrap_or(buf.len());
    String::from_utf8_lossy(&buf[..end]).into_owned()
}

/// Writes `Vec3` in little-endian IEEE 754 order (12 bytes).
fn write_vec3_le(out: &mut Vec<u8>, v: Vec3) {
    out.extend_from_slice(&v.x.to_le_bytes());
    out.extend_from_slice(&v.y.to_le_bytes());
    out.extend_from_slice(&v.z.to_le_bytes());
}

/// Reads `Vec3` in little-endian IEEE 754 order (12 bytes).
fn read_vec3_le(buf: &[u8], off: &mut usize) -> Option<Vec3> {
    let x = read_f32_le(buf, off)?;
    let y = read_f32_le(buf, off)?;
    let z = read_f32_le(buf, off)?;
    Some(Vec3::new(x, y, z))
}

fn read_u8(buf: &[u8], off: &mut usize) -> Option<u8> {
    let b = *buf.get(*off)?;
    *off += 1;
    Some(b)
}

fn read_u16_le(buf: &[u8], off: &mut usize) -> Option<u16> {
    let slice = buf.get(*off..*off + 2)?;
    *off += 2;
    Some(u16::from_le_bytes([slice[0], slice[1]]))
}

fn read_u32_le(buf: &[u8], off: &mut usize) -> Option<u32> {
    let slice = buf.get(*off..*off + 4)?;
    *off += 4;
    Some(u32::from_le_bytes([slice[0], slice[1], slice[2], slice[3]]))
}

fn read_i32_le(buf: &[u8], off: &mut usize) -> Option<i32> {
    let slice = buf.get(*off..*off + 4)?;
    *off += 4;
    Some(i32::from_le_bytes([slice[0], slice[1], slice[2], slice[3]]))
}

fn read_f32_le(buf: &[u8], off: &mut usize) -> Option<f32> {
    let slice = buf.get(*off..*off + 4)?;
    *off += 4;
    Some(f32::from_le_bytes([slice[0], slice[1], slice[2], slice[3]]))
}

// ============================================================================
// World / Scene / PathWeb / Collision / Audio Simulation Model
// ============================================================================

/// Sound state attached to a `FRAME_SOUND` frame.
#[derive(Debug, Clone, PartialEq)]
pub struct SimSoundState {
    pub sound_id: i32,
    pub file_name: String,
    pub sound_type: u32,
    pub on: bool,
    pub looping: bool,
    pub playing: bool,
    pub volume: f32,
    pub out_vol: f32,
    pub curr_time: u32,
    pub cone_in: f32,
    pub cone_out: f32,
    pub range_near: f32,
    pub range_far: f32,
    pub range_mid: f32,
    pub range_mid_vol: f32,
}

impl Default for SimSoundState {
    fn default() -> Self {
        Self {
            sound_id: -1,
            file_name: String::new(),
            sound_type: 0,
            on: false,
            looping: false,
            playing: false,
            volume: 1.0,
            out_vol: 0.0,
            curr_time: 0,
            cone_in: 0.0,
            cone_out: 0.0,
            range_near: 0.0,
            range_far: 0.0,
            range_mid: 0.0,
            range_mid_vol: 0.0,
        }
    }
}

/// Point light state attached to a `FRAME_LIGHT` frame.
#[derive(Debug, Clone, PartialEq)]
pub struct SimLightState {
    pub light_type: u32,
    pub diffuse: Vec3,
    pub diffuse_power: f32,
    pub range_near: f32,
    pub range_far: f32,
    pub mode: u32,
    pub in_primary_sector: bool,
}

impl Default for SimLightState {
    fn default() -> Self {
        Self {
            light_type: 0,
            diffuse: Vec3::ZERO,
            diffuse_power: 1.0,
            range_near: 0.0,
            range_far: 0.0,
            mode: 0,
            in_primary_sector: false,
        }
    }
}

/// Projector visual state attached to a `RAIL_PROJECTOR` visual.
#[derive(Debug, Clone, PartialEq)]
pub struct SimProjectorState {
    pub texture: String,
    pub color: Vec3,
    pub orthogonal: bool,
    pub mode: u32,
}

impl Default for SimProjectorState {
    fn default() -> Self {
        Self {
            texture: String::new(),
            color: Vec3::new(1.0, 1.0, 1.0),
            orthogonal: false,
            mode: 0,
        }
    }
}

/// Simulated LS3DF `I3D_frame` node.
#[derive(Debug, Clone, PartialEq)]
pub struct SimFrame {
    pub id: FrameId,
    pub frame_type: u32,
    pub name: String,
    pub file_name: String,
    pub property: String,
    pub pos: Vec3,
    pub rot: Quat,
    pub scale: Vec3,
    pub local_matrix: Mat4,
    pub world_matrix: Mat4,
    pub world_scale: Vec3,
    pub on: bool,
    pub parent: Option<FrameId>,
    pub children: Vec<FrameId>,
    pub owner_frame: Option<FrameId>,
    pub actor_id: Option<ActorId>,
    pub hr_bvol: BVolume,
    pub hr_bvol_w: BVolume,
    pub dummy_bbox: BBox,
    pub sector_id: Option<FrameId>,
    pub debustized: bool,
    pub released: bool,
    pub update_count: u32,
    pub sound: Option<SimSoundState>,
    pub light: Option<SimLightState>,
    pub projector: Option<SimProjectorState>,
}

impl SimFrame {
    pub fn new(id: FrameId, frame_type: u32, name: impl Into<String>) -> Self {
        Self {
            id,
            frame_type,
            name: name.into(),
            file_name: String::new(),
            property: String::new(),
            pos: Vec3::ZERO,
            rot: Quat::IDENTITY,
            scale: Vec3::new(1.0, 1.0, 1.0),
            local_matrix: Mat4::IDENTITY,
            world_matrix: Mat4::IDENTITY,
            world_scale: Vec3::new(1.0, 1.0, 1.0),
            on: true,
            parent: None,
            children: Vec::new(),
            owner_frame: None,
            actor_id: None,
            hr_bvol: BVolume {
                bbox: BBox {
                    min: Vec3::new(-1.0, 0.0, -4.0),
                    max: Vec3::new(1.0, 3.0, 4.0),
                },
                bsphere: BSphere {
                    pos: Vec3::new(0.0, 1.5, 0.0),
                    radius: 4.5,
                },
            },
            hr_bvol_w: BVolume {
                bbox: BBox {
                    min: Vec3::new(-0.4, -0.4, -0.4),
                    max: Vec3::new(0.4, 0.4, 0.4),
                },
                bsphere: BSphere {
                    pos: Vec3::ZERO,
                    radius: 0.4,
                },
            },
            dummy_bbox: BBox {
                min: Vec3::new(-1.0, 0.0, -4.0),
                max: Vec3::new(1.0, 3.0, 4.0),
            },
            sector_id: None,
            debustized: false,
            released: false,
            update_count: 0,
            sound: if frame_type == FRAME_SOUND {
                Some(SimSoundState::default())
            } else {
                None
            },
            light: if frame_type == FRAME_LIGHT {
                Some(SimLightState::default())
            } else {
                None
            },
            projector: None,
        }
    }

    pub fn recompute_matrices(&mut self) {
        let mut rm = self.rot.rotation_matrix();
        for c in 0..3 {
            rm.m[0][c] *= self.scale.x;
            rm.m[1][c] *= self.scale.y;
            rm.m[2][c] *= self.scale.z;
        }
        rm.m[3][0] = self.pos.x;
        rm.m[3][1] = self.pos.y;
        rm.m[3][2] = self.pos.z;
        rm.m[3][3] = 1.0;
        self.local_matrix = rm;
        self.world_matrix = rm;
        self.world_scale = self.scale;
    }

    #[inline]
    pub fn get_dir(&self) -> Vec3 {
        self.rot.get_dir().normalized()
    }

    #[inline]
    pub fn set_dir(&mut self, dir: Vec3, roll: f32) {
        self.rot.set_dir(dir, roll);
    }

    #[inline]
    pub fn world_pos(&self) -> Vec3 {
        self.world_matrix.row(3)
    }
}

/// Dynamic collision entry matching `tDynamicCollObject` (`g_colls.h`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct DynCollObject {
    pub id: CollId,
    pub coll_type: u32,
    pub frame: Option<FrameId>,
    pub flags: u32,
    pub bsphere: BSphere,
    pub bbox: BBox,
    pub matrix: Mat4,
    pub inv_matrix: Mat4,
    pub owner_actor: Option<ActorId>,
    pub inserted: bool,
    pub update_count: u32,
}

/// Using object entry registered with `C_using_object` (`tools.h`).
#[derive(Debug, Clone, PartialEq)]
pub struct UsingObjectEntry {
    pub actor_id: ActorId,
    pub tag: u32,
    pub pos: Vec3,
    pub radius_sq: f32,
    pub matrix_frame: Option<FrameId>,
    pub flags: u32,
    pub frame: Option<FrameId>,
    pub item_id: i32,
    pub action_id: i32,
}

/// Path web connection (`C_web_connection`, `pathweb.h`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WebConn {
    pub node: u16,
    pub flags: u16,
    pub distance: f32,
}

/// Path web node (`C_web_node`, `pathweb.h`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct WebNode {
    pub pos: Vec3,
    pub flags: u16,
    pub id: u16,
    pub conns: Vec<WebConn>,
}

/// Path web graph (`C_web_path`, `pathweb.h`).
#[derive(Debug, Clone, Default)]
pub struct WebPath {
    pub nodes: Vec<WebNode>,
}

impl WebPath {
    pub fn find_node_id(&self, id: u32) -> Option<usize> {
        self.nodes.iter().position(|n| u32::from(n.id) == id)
    }

    pub fn is_stop_point(&self, index: usize) -> bool {
        self.nodes
            .get(index)
            .is_some_and(|n| (n.flags & WEBF_STOP) != 0)
    }

    /// Nearest node matching `flags` (and not `WEBF_BLOCKED`), matching `C_web_path::GetNearNode`.
    pub fn get_near_node(&self, pos: Vec3, min_radius: f32, flags: u16) -> Option<usize> {
        let min_sq = if min_radius > 0.0 {
            min_radius * min_radius
        } else {
            -1.0
        };
        let mut best_idx = None;
        let mut best_sq = f32::MAX;
        for (idx, n) in self.nodes.iter().enumerate() {
            if (n.flags & WEBF_BLOCKED) != 0 || (n.flags & flags) == 0 {
                continue;
            }
            let d2 = (n.pos - pos).magnitude2();
            if min_sq >= 0.0 && d2 < min_sq {
                continue;
            }
            if d2 < best_sq {
                best_sq = d2;
                best_idx = Some(idx);
            }
        }
        best_idx
    }

    /// Toggles bidirectional connection between `node1` and `node2` (`C_web_path::CreateConnect`).
    pub fn create_connect(&mut self, node1: usize, node2: usize) {
        if node1 >= self.nodes.len() || node2 >= self.nodes.len() || node1 == node2 {
            return;
        }
        let n1 = node1 as u16;
        let n2 = node2 as u16;
        let existing = self.nodes[node1].conns.iter().position(|c| c.node == n2);
        if let Some(idx) = existing {
            self.nodes[node1].conns.remove(idx);
            if let Some(rev) = self.nodes[node2].conns.iter().position(|c| c.node == n1) {
                self.nodes[node2].conns.remove(rev);
            }
        } else {
            let dist = (self.nodes[node2].pos - self.nodes[node1].pos).magnitude();
            self.nodes[node1].conns.push(WebConn {
                node: n2,
                flags: WEBF_RAIL,
                distance: dist,
            });
            self.nodes[node2].conns.push(WebConn {
                node: n1,
                flags: WEBF_RAIL,
                distance: dist,
            });
        }
    }

    /// Marks the edge `node1 -> node2` as one-way (`WEBF_ONEWAY`) and clears it on `node2 -> node1`
    /// when `both == false` (`C_web_path::FlipOneWay`).
    pub fn flip_one_way(&mut self, node1: usize, node2: usize, both: bool) {
        if node1 >= self.nodes.len() || node2 >= self.nodes.len() {
            return;
        }
        let n1 = node1 as u16;
        let n2 = node2 as u16;
        if let Some(c) = self.nodes[node1].conns.iter_mut().find(|c| c.node == n2) {
            c.flags |= WEBF_ONEWAY;
        }
        if let Some(c) = self.nodes[node2].conns.iter_mut().find(|c| c.node == n1) {
            if both {
                c.flags |= WEBF_ONEWAY;
            } else {
                c.flags &= !WEBF_ONEWAY;
            }
        }
    }
}

/// Road crossing entry (`S_road_crossing`, `road_web.h`).
#[derive(Debug, Clone, PartialEq)]
pub struct RoadCrossing {
    pub pos: Vec3,
    pub semaphore: bool,
    pub conns: [u16; 4],
}

/// Road node entry (`S_road_node`, `road_web.h`).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct RoadNode {
    pub pos: Vec3,
}

/// Road network used for semaphore placement (`C_roads`).
#[derive(Debug, Clone, Default)]
pub struct RoadNetwork {
    pub crossings: Vec<RoadCrossing>,
    pub nodes: Vec<RoadNode>,
}

/// Rail semaphore record (`S_rail_semaphore`, `C_railway.h`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RailSemaphore {
    pub crossing_index: usize,
    pub web_node_index: usize,
}

/// Rail schedule entry (`S_shedule_item`, `C_railway.h`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScheduleItem {
    pub web_node_index: usize,
    pub time_ms: u32,
}

/// Exported boarding entry for waiting pedestrians (`rentry`, `C_railway.h`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StationEntry {
    pub wagon: u32,
    pub entry: u32,
    pub pos: Vec3,
    pub dir: Vec3,
}

/// Result of a sphere sweep query (`g_collision::TestSphereB`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SphereSweepHit {
    pub flags: u32,
    pub frame: Option<FrameId>,
    pub owner_actor: Option<ActorId>,
    pub hit_pos: Vec3,
    pub normal: Vec3,
}

/// Recorded collision forwarded to another actor.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RecordedActorCollision {
    pub caller: ActorId,
    pub hit_pos: Vec3,
    pub vel: Vec3,
    pub normal: Vec3,
    pub mass: f32,
    pub frame: Option<FrameId>,
}

/// Recorded hit forwarded to another actor.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RecordedActorHit {
    pub hit_type: i32,
    pub dir: Vec3,
    pub pos: Vec3,
    pub normal: Vec3,
    pub damage: f32,
    pub attacker: Option<ActorId>,
    pub part: u32,
    pub frame: Option<FrameId>,
}

/// Recorded `C_car::DoCollisionStatic` impulse.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RecordedCarImpulse {
    pub hit_pos: Vec3,
    pub normal: Vec3,
    pub vel: Vec3,
}

/// Recorded free-person transfer back to `C_traffic_generator`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FreePersonRecord {
    pub model_frame: FrameId,
    pub railway_actor: ActorId,
    pub is_tram: bool,
}

/// Recorded broken glass effect (`VE_BreakageGlass::BreakGlass`).
#[derive(Debug, Clone, PartialEq)]
pub struct BrokenGlassEvent {
    pub frame: FrameId,
    pub pos: Vec3,
    pub sound_file: String,
}

/// Snapshot of another railway vehicle for `FindVehicleAhead` / `StopBehindVehicleAhead`.
#[derive(Debug, Clone, PartialEq)]
pub struct RailAheadSnapshot {
    pub first_back_node: Option<usize>,
    pub frame_pos: Vec3,
    pub last_wagon_pos: Vec3,
}

/// External actor summary tracked in `RailWorld`.
#[derive(Debug, Clone, PartialEq)]
pub struct WorldActorInfo {
    pub actor_id: ActorId,
    pub actor_type: i32,
    pub act_state: i32,
    pub number: i32,
    pub frame: Option<FrameId>,
    pub pos: Vec3,
    pub dir: Vec3,
    pub velocity: Vec3,
    pub speed: f32,
    pub material_id: i32,
    pub car_actor: Option<ActorId>,
    pub active: bool,
    pub inactive: bool,
    pub traffic_models: Vec<String>,
    pub dyn_rvel_o1: Vec3,
    pub dyn_rvel_o2: Vec3,
    pub dyn_mass: f32,
    pub dyn_inv_inertia_mat: Mat4,
    pub received_collisions: Vec<RecordedActorCollision>,
    pub received_hits: Vec<RecordedActorHit>,
    pub car_static_impulses: Vec<RecordedCarImpulse>,
}

impl WorldActorInfo {
    pub fn new(actor_id: ActorId, actor_type: i32) -> Self {
        Self {
            actor_id,
            actor_type,
            act_state: ACTSTATE_ACTIVE,
            number: actor_id as i32,
            frame: None,
            pos: Vec3::ZERO,
            dir: Vec3::UNIT_Z,
            velocity: Vec3::ZERO,
            speed: 0.0,
            material_id: 0,
            car_actor: None,
            active: true,
            inactive: false,
            traffic_models: Vec::new(),
            dyn_rvel_o1: Vec3::ZERO,
            dyn_rvel_o2: Vec3::ZERO,
            dyn_mass: 100.0,
            dyn_inv_inertia_mat: Mat4::IDENTITY,
            received_collisions: Vec::new(),
            received_hits: Vec::new(),
            car_static_impulses: Vec::new(),
        }
    }
}

/// Full pure-std simulation world for `C_railway`, `C_turnout`, `C_wagon`, and `C_rail_generator`.
#[derive(Debug, Clone)]
pub struct RailWorld {
    pub frames: BTreeMap<FrameId, SimFrame>,
    pub colls: BTreeMap<CollId, DynCollObject>,
    pub radar_objects: BTreeMap<CollId, u32>,
    pub using_objects: Vec<UsingObjectEntry>,
    pub web_path: WebPath,
    pub roads: RoadNetwork,
    pub actors: BTreeMap<ActorId, WorldActorInfo>,
    pub salina_v_kine: bool,
    pub night_mission: bool,
    pub game_effects: i32,
    pub semaphore_phase_x: usize,
    pub semaphore_phase_z: usize,
    pub camera_pos: Vec3,
    pub player_actor: Option<ActorId>,
    pub don_ocas_actor: Option<ActorId>,
    pub primary_sector: FrameId,
    pub current_time_ms: u32,
    pub last_actor_number: i32,
    pub act_state_changed: bool,
    pub rain_dummy: Option<FrameId>,
    pub weather_dummies: BTreeSet<FrameId>,
    pub schedule_table: Vec<ScheduleItem>,
    pub semaphores: Vec<RailSemaphore>,
    pub rlws: Vec<ActorId>,
    pub rail_snapshots: BTreeMap<ActorId, RailAheadSnapshot>,
    pub free_persons: Vec<FreePersonRecord>,
    pub panic_models: Vec<FrameId>,
    pub exported_station_entries: Vec<StationEntry>,
    pub broken_glass_events: Vec<BrokenGlassEvent>,
    pub script_events: Vec<(ActorId, i32)>,
    pub wagon_recompile_count: u32,
    pub invalid_sound_ids: BTreeSet<i32>,
    pub failed_model_files: BTreeSet<String>,
    pub failed_sound_files: BTreeSet<String>,
    pub buffered_models: BTreeMap<String, Vec<FrameId>>,
    pub buffered_sounds: BTreeMap<(ActorId, usize), FrameId>,
    pub stored_models: Vec<FrameId>,
    pub stored_sounds: Vec<(ActorId, usize, FrameId)>,
    pub sphere_sweep_hit: Option<SphereSweepHit>,
    pub col_hierarchy_hits: Vec<FrameId>,
    pub vehicle_floor_hit: Option<Vec3>,
    next_frame_id: FrameId,
    next_coll_id: CollId,
    next_person_id: PersonId,
    rng_state: u32,
}

impl Default for RailWorld {
    fn default() -> Self {
        let mut frames = BTreeMap::new();
        frames.insert(1, SimFrame::new(1, FRAME_SECTOR, "PrimarySector"));
        Self {
            frames,
            colls: BTreeMap::new(),
            radar_objects: BTreeMap::new(),
            using_objects: Vec::new(),
            web_path: WebPath::default(),
            roads: RoadNetwork::default(),
            actors: BTreeMap::new(),
            salina_v_kine: false,
            night_mission: false,
            game_effects: OPTION_HIGH,
            semaphore_phase_x: 0,
            semaphore_phase_z: 5,
            camera_pos: Vec3::ZERO,
            player_actor: None,
            don_ocas_actor: None,
            primary_sector: 1,
            current_time_ms: 0,
            last_actor_number: 0,
            act_state_changed: false,
            rain_dummy: None,
            weather_dummies: BTreeSet::new(),
            schedule_table: Vec::new(),
            semaphores: Vec::new(),
            rlws: Vec::new(),
            rail_snapshots: BTreeMap::new(),
            free_persons: Vec::new(),
            panic_models: Vec::new(),
            exported_station_entries: Vec::new(),
            broken_glass_events: Vec::new(),
            script_events: Vec::new(),
            wagon_recompile_count: 0,
            invalid_sound_ids: BTreeSet::new(),
            failed_model_files: BTreeSet::new(),
            failed_sound_files: BTreeSet::new(),
            buffered_models: BTreeMap::new(),
            buffered_sounds: BTreeMap::new(),
            stored_models: Vec::new(),
            stored_sounds: Vec::new(),
            sphere_sweep_hit: None,
            col_hierarchy_hits: Vec::new(),
            vehicle_floor_hit: None,
            next_frame_id: 100,
            next_coll_id: 1,
            next_person_id: 1,
            rng_state: 0x1357_9bdf,
        }
    }
}

impl RailWorld {
    /// Deterministic VC6 MSVCRT `rand()` returning `0..=32767`.
    pub fn rand_raw(&mut self) -> u32 {
        self.rng_state = self
            .rng_state
            .wrapping_mul(214_013)
            .wrapping_add(2_531_011);
        (self.rng_state >> 16) & 0x7fff
    }

    /// Deterministic `[0.0, 1.0)` float matching `rnd()`.
    pub fn rnd_f32(&mut self) -> f32 {
        self.rand_raw() as f32 / 32768.0
    }

    /// Deterministic `0..n` integer matching `rnd(int n)` (0 when `n <= 0`).
    pub fn rnd_int(&mut self, n: i32) -> i32 {
        if n <= 0 {
            return 0;
        }
        (self.rand_raw() % (n as u32)) as i32
    }

    pub fn alloc_person_id(&mut self) -> PersonId {
        let id = self.next_person_id;
        self.next_person_id = self.next_person_id.wrapping_add(1);
        id
    }

    pub fn create_frame(&mut self, frame_type: u32, name: impl Into<String>) -> FrameId {
        let id = self.next_frame_id;
        self.next_frame_id = self.next_frame_id.wrapping_add(1);
        let mut frm = SimFrame::new(id, frame_type, name);
        frm.recompute_matrices();
        self.frames.insert(id, frm);
        id
    }

    pub fn add_child(&mut self, parent: FrameId, child: FrameId) {
        if let Some(old_parent) = self.frames.get(&child).and_then(|f| f.parent) {
            if let Some(p) = self.frames.get_mut(&old_parent) {
                p.children.retain(|&c| c != child);
            }
        }
        if let Some(c) = self.frames.get_mut(&child) {
            c.parent = Some(parent);
            c.owner_frame = Some(parent);
        }
        if let Some(p) = self.frames.get_mut(&parent) {
            if !p.children.contains(&child) {
                p.children.push(child);
            }
        }
    }

    pub fn link_frame(&mut self, child: FrameId, new_parent: Option<FrameId>) {
        if let Some(old_parent) = self.frames.get(&child).and_then(|f| f.parent) {
            if let Some(p) = self.frames.get_mut(&old_parent) {
                p.children.retain(|&c| c != child);
            }
        }
        if let Some(c) = self.frames.get_mut(&child) {
            c.parent = new_parent;
            c.owner_frame = new_parent;
        }
        if let Some(np) = new_parent {
            if let Some(p) = self.frames.get_mut(&np) {
                if !p.children.contains(&child) {
                    p.children.push(child);
                }
            }
        }
    }

    pub fn find_frame_by_name(&self, name: &str) -> Option<FrameId> {
        self.frames
            .values()
            .find(|f| !f.released && f.name == name)
            .map(|f| f.id)
    }

    pub fn find_child_frame(
        &self,
        root: FrameId,
        name: &str,
        enum_flags: u32,
    ) -> Option<FrameId> {
        let mut stack = vec![root];
        let mut steps = 0usize;
        while let Some(fid) = stack.pop() {
            if steps >= MAX_WALK_STEPS {
                break;
            }
            steps += 1;
            if let Some(frm) = self.frames.get(&fid) {
                for &cid in &frm.children {
                    if let Some(child) = self.frames.get(&cid) {
                        if !child.released
                            && frame_matches_enum(child.frame_type, enum_flags)
                            && child.name == name
                        {
                            return Some(cid);
                        }
                        stack.push(cid);
                    }
                }
            }
        }
        None
    }

    pub fn collect_children_by_flags(&self, root: FrameId, enum_flags: u32) -> Vec<FrameId> {
        let mut out = Vec::new();
        let mut stack = vec![root];
        let mut steps = 0usize;
        while let Some(fid) = stack.pop() {
            if steps >= MAX_WALK_STEPS {
                break;
            }
            steps += 1;
            if let Some(frm) = self.frames.get(&fid) {
                for &cid in frm.children.iter().rev() {
                    if let Some(child) = self.frames.get(&cid) {
                        if !child.released {
                            if frame_matches_enum(child.frame_type, enum_flags) {
                                out.push(cid);
                            }
                            stack.push(cid);
                        }
                    }
                }
            }
        }
        out
    }

    pub fn set_frame_on(&mut self, fid: FrameId, on: bool) {
        if let Some(f) = self.frames.get_mut(&fid) {
            f.on = on;
        }
    }

    pub fn set_frame_sector(&mut self, fid: FrameId) {
        if let Some(f) = self.frames.get_mut(&fid) {
            f.sector_id = Some(self.primary_sector);
        }
    }

    pub fn update_frame(&mut self, fid: FrameId) {
        if let Some(f) = self.frames.get_mut(&fid) {
            f.recompute_matrices();
            f.update_count = f.update_count.saturating_add(1);
        }
    }

    pub fn release_frame(&mut self, fid: FrameId) {
        if let Some(f) = self.frames.get_mut(&fid) {
            f.released = true;
        }
    }

    pub fn debustize_frame(&mut self, fid: FrameId) {
        if let Some(f) = self.frames.get_mut(&fid) {
            f.debustized = true;
        }
    }

    pub fn open_or_get_model(&mut self, model_name: &str) -> Option<FrameId> {
        if let Some(list) = self.buffered_models.get_mut(model_name) {
            if let Some(fid) = list.pop() {
                if let Some(f) = self.frames.get_mut(&fid) {
                    f.released = false;
                }
                return Some(fid);
            }
        }
        if self.failed_model_files.contains(model_name) {
            return None;
        }
        let fid = self.create_frame(FRAME_MODEL, model_name);
        if let Some(f) = self.frames.get_mut(&fid) {
            f.file_name = model_name.to_string();
        }
        Some(fid)
    }

    pub fn open_sound_file(&mut self, file_name: &str) -> Option<FrameId> {
        if self.failed_sound_files.contains(file_name) {
            return None;
        }
        let sid = self.create_frame(FRAME_SOUND, file_name);
        if let Some(f) = self.frames.get_mut(&sid) {
            if let Some(snd) = f.sound.as_mut() {
                snd.file_name = file_name.to_string();
            }
        }
        Some(sid)
    }

    pub fn construct_sound(&mut self, sid: FrameId, sound_id: i32) -> bool {
        if self.invalid_sound_ids.contains(&sound_id) {
            return false;
        }
        if let Some(f) = self.frames.get_mut(&sid) {
            if let Some(snd) = f.sound.as_mut() {
                snd.sound_id = sound_id;
                return true;
            }
        }
        false
    }

    pub fn set_sound_on(&mut self, sid: FrameId, on: bool) {
        if let Some(f) = self.frames.get_mut(&sid) {
            if let Some(snd) = f.sound.as_mut() {
                snd.on = on;
                snd.playing = on;
            }
        }
    }

    pub fn set_sound_volume(&mut self, sid: FrameId, volume: f32) {
        if let Some(f) = self.frames.get_mut(&sid) {
            if let Some(snd) = f.sound.as_mut() {
                snd.volume = volume;
            }
        }
    }

    pub fn is_sound_playing(&self, sid: FrameId) -> bool {
        self.frames
            .get(&sid)
            .and_then(|f| f.sound.as_ref())
            .is_some_and(|s| s.playing)
    }

    pub fn dyn_insert(&mut self, mut obj: DynCollObject) -> CollId {
        if obj.id == 0 {
            obj.id = self.next_coll_id;
            self.next_coll_id = self.next_coll_id.wrapping_add(1);
        }
        obj.inserted = true;
        let id = obj.id;
        self.colls.insert(id, obj);
        id
    }

    pub fn dyn_reinsert(&mut self, coll_id: CollId) {
        if let Some(c) = self.colls.get_mut(&coll_id) {
            c.inserted = true;
        }
    }

    pub fn dyn_erase(&mut self, coll_id: CollId) {
        if let Some(c) = self.colls.get_mut(&coll_id) {
            c.inserted = false;
        }
    }

    pub fn dyn_update(&mut self, coll_id: CollId, bsphere_pos: Vec3, matrix: Option<Mat4>, inv: Option<Mat4>) {
        if let Some(c) = self.colls.get_mut(&coll_id) {
            c.bsphere.pos = bsphere_pos;
            if let Some(m) = matrix {
                c.matrix = m;
            }
            if let Some(im) = inv {
                c.inv_matrix = im;
            }
            c.update_count = c.update_count.saturating_add(1);
        }
    }

    pub fn radar_add(&mut self, coll_id: CollId, color: u32) {
        self.radar_objects.insert(coll_id, color);
    }

    pub fn radar_remove(&mut self, coll_id: CollId) {
        self.radar_objects.remove(&coll_id);
    }

    pub fn add_using_object(&mut self, entry: UsingObjectEntry) {
        if !self
            .using_objects
            .iter()
            .any(|u| u.actor_id == entry.actor_id && u.tag == entry.tag)
        {
            self.using_objects.push(entry);
        }
    }

    pub fn del_using_object(&mut self, actor_id: ActorId, tag: u32) {
        self.using_objects
            .retain(|u| !(u.actor_id == actor_id && u.tag == tag));
    }

    pub fn semaphore_phase_value(&self, axis_is_x: bool) -> usize {
        let raw = if axis_is_x {
            self.semaphore_phase_x
        } else {
            self.semaphore_phase_z
        };
        raw % RAIL_SEMAPHORE_COLORS.len()
    }
}

fn frame_matches_enum(frame_type: u32, enum_flags: u32) -> bool {
    if enum_flags == ENUMF_ALL {
        return true;
    }
    match frame_type {
        FRAME_VISUAL => (enum_flags & ENUMF_VISUAL) != 0,
        FRAME_LIGHT => (enum_flags & ENUMF_LIGHT) != 0,
        FRAME_DUMMY => (enum_flags & ENUMF_DUMMY) != 0,
        FRAME_TARGET => (enum_flags & ENUMF_TARGET) != 0,
        _ => false,
    }
}

// ============================================================================
// Shared Actor Base (`C_actor` lifecycle, state & 13-byte savegame header)
// ============================================================================

/// Shared base fields matching `C_actor` (`actors/C_actor.h`).
#[derive(Debug, Clone, PartialEq)]
pub struct ActorBase {
    pub actor_id: ActorId,
    pub actor_type: i32,
    pub act_state: i32,
    pub number: i32,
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
    pub frame: Option<FrameId>,
    pub own_frame: bool,
}

impl ActorBase {
    pub fn new(actor_id: ActorId, actor_type: i32) -> Self {
        Self {
            actor_id,
            actor_type,
            act_state: ACTSTATE_ACTIVE,
            number: 0,
            pos: Vec3::ZERO,
            dir: Vec3::UNIT_Z,
            saved_pos: Vec3::ZERO,
            saved_rot: Quat::IDENTITY,
            saved_parent: None,
            saved_on: true,
            alive: false,
            dead: false,
            rendered: false,
            frame_actor_set: false,
            not_saved: false,
            frame: None,
            own_frame: false,
        }
    }

    /// Faithful `C_actor::Init` (`game/actors/C_actor.cpp:940`).
    pub fn init(&mut self, frm: Option<FrameId>, world: &mut RailWorld) -> bool {
        let Some(fid) = frm else {
            return false;
        };
        let existing_owner = match world.frames.get(&fid) {
            Some(f) if !f.released => f.actor_id,
            _ => return false,
        };
        if let Some(owner) = existing_owner {
            if owner != self.actor_id {
                return false;
            }
        }
        self.frame = Some(fid);
        if let Some(f) = world.frames.get_mut(&fid) {
            f.actor_id = None;
        }
        world.last_actor_number = world.last_actor_number.wrapping_add(1);
        self.number = world.last_actor_number;
        self.own_frame = false;
        if let Some(target_e) = world.find_child_frame(fid, "targetE", ENUMF_TARGET) {
            world.set_frame_on(target_e, false);
        }
        if let Some(target_n) = world.find_child_frame(fid, "targetN", ENUMF_TARGET) {
            world.set_frame_on(target_n, false);
        }
        self.act_state = ACTSTATE_ACTIVE;
        true
    }

    /// Faithful `C_actor::GameInit` (`game/actors/C_actor.cpp:999`).
    pub fn game_init(&mut self, world: &mut RailWorld) {
        self.act_state = ACTSTATE_ACTIVE;
        self.not_saved = self.actor_type == ACTOR_ACTOR;
        if let Some(fid) = self.frame {
            if let Some(f) = world.frames.get_mut(&fid) {
                if f.actor_id.is_some() {
                    self.frame_actor_set = false;
                } else {
                    self.frame_actor_set = true;
                    f.actor_id = Some(self.actor_id);
                }
                self.saved_on = f.on;
                self.saved_pos = f.pos;
                self.saved_rot = f.rot;
                self.saved_parent = f.parent;
                self.pos = f.pos;
                self.dir = f.get_dir();
            }
        } else {
            self.pos = Vec3::ZERO;
            self.dir = Vec3::UNIT_Z;
        }
        self.dead = false;
        self.alive = true;
        self.rendered = false;
    }

    /// Faithful `C_actor::GameDone` (`game/actors/C_actor.cpp:1066`).
    pub fn game_done(&mut self, world: &mut RailWorld) {
        let Some(fid) = self.frame else {
            return;
        };
        world.set_frame_on(fid, true);
        world.link_frame(fid, self.saved_parent);
        if let Some(f) = world.frames.get_mut(&fid) {
            f.pos = self.saved_pos;
            f.rot = self.saved_rot;
            f.recompute_matrices();
            f.update_count = f.update_count.saturating_add(1);
            f.on = self.saved_on;
            if self.frame_actor_set && f.actor_id.is_some() {
                f.actor_id = None;
            }
        }
    }

    /// Faithful `C_actor::SetActState` (`game/actors/C_actor.cpp:1311`).
    pub fn set_act_state(&mut self, state: i32, world: &mut RailWorld) {
        if self.act_state == ACTSTATE_NONE || self.act_state == state {
            return;
        }
        world.act_state_changed = true;
        self.act_state = state;
    }

    /// Faithful `C_actor::SaveGameSave` (`game/actors/C_actor.cpp:1207`, 13 bytes packed).
    pub fn save_game_save(&self, out: &mut Vec<u8>, world: &RailWorld) -> bool {
        let frame_on = self
            .frame
            .and_then(|fid| world.frames.get(&fid))
            .is_some_and(|f| f.on);
        out.push(ACTOR_SAVEGAME_VERSION);
        out.push(self.act_state as u8);
        out.extend_from_slice(&self.number.to_le_bytes());
        out.push(u8::from(self.alive));
        out.push(u8::from(self.dead));
        out.push(u8::from(frame_on));
        out.extend_from_slice(&0_i32.to_le_bytes());
        true
    }

    /// Faithful `C_actor::SaveGameLoad` (`game/actors/C_actor.cpp:1254`, 13 bytes packed).
    pub fn save_game_load(
        &mut self,
        buf: &[u8],
        off: &mut usize,
        world: &mut RailWorld,
    ) -> bool {
        let Some(version) = read_u8(buf, off) else {
            return false;
        };
        if version != ACTOR_SAVEGAME_VERSION {
            return false;
        }
        let Some(state_byte) = read_u8(buf, off) else {
            return false;
        };
        let Some(number) = read_i32_le(buf, off) else {
            return false;
        };
        let Some(alive_b) = read_u8(buf, off) else {
            return false;
        };
        let Some(dead_b) = read_u8(buf, off) else {
            return false;
        };
        let Some(frame_on_b) = read_u8(buf, off) else {
            return false;
        };
        let Some(_num_models) = read_i32_le(buf, off) else {
            return false;
        };
        self.number = number;
        self.dead = dead_b != 0;
        self.alive = alive_b != 0;
        if let Some(fid) = self.frame {
            world.set_frame_on(fid, frame_on_b != 0);
        }
        self.set_act_state(i32::from(state_byte), world);
        true
    }
}

// ============================================================================
// Railway Subsystems (`S_RailSeats`, `rail_entries`, `rail_doors`, `rail_glass`, `S_rail_human`)
// ============================================================================

/// Seat row inside a railway wagon (`rail_seat_row`, `C_railway.h`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct RailSeatRow {
    pub start: Vec3,
    pub end: Vec3,
    pub dir: Vec3,
    pub first_seat: u32,
    pub num_seats: u32,
    pub wagon: u32,
    pub states: Vec<u32>,
    pub owners: Vec<Option<PersonId>>,
}

/// Railway seat manager (`S_RailSeats`, `C_railway.h`).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct RailSeats {
    pub rows: Vec<RailSeatRow>,
    pub find_counter: u32,
}

impl RailSeats {
    pub fn add_row(&mut self, row: RailSeatRow) {
        self.rows.push(row);
    }

    pub fn init(&mut self, total_wagons: usize) {
        if self.rows.is_empty() || total_wagons == 0 {
            return;
        }
        let rows_per_wagon = self.rows.len();
        let template = self.rows.clone();
        self.rows.clear();
        for _ in 0..total_wagons {
            self.rows.extend(template.iter().cloned());
        }
        let mut seat: u32 = 0;
        for (i, row) in self.rows.iter_mut().enumerate() {
            let d = row.end - row.start;
            let len = d.magnitude();
            let n = d.normalized();
            let wagon = (i / rows_per_wagon) as u32;
            let mut across = n.cross(Vec3::UNIT_Y).normalized();
            let side = -across.dot(row.start);
            if side < 0.0 {
                across = -across;
            }
            row.wagon = wagon;
            row.dir = across;
            row.first_seat = seat;
            let count = (len as u32).max(1);
            row.num_seats = count;
            row.states = vec![RSEAT_FREE; count as usize];
            row.owners = vec![None; count as usize];
            seat = seat.saturating_add(count);
        }
    }

    pub fn destroy(&mut self) {
        self.rows.clear();
    }

    pub fn get_seat_pos(&self, seat: u32) -> Vec3 {
        for row in &self.rows {
            if seat >= row.first_seat && seat < row.first_seat.saturating_add(row.num_seats) {
                let s = (seat - row.first_seat) as f32;
                let n = (row.end - row.start).normalized();
                return row.start + n * s;
            }
        }
        Vec3::ZERO
    }

    pub fn get_seat_dir(&self, seat: u32) -> Vec3 {
        for row in &self.rows {
            if seat >= row.first_seat && seat < row.first_seat.saturating_add(row.num_seats) {
                return row.dir;
            }
        }
        Vec3::ZERO
    }

    pub fn find_free_seat(&mut self, wagon: u32, pos: Option<Vec3>, dist: f32) -> u32 {
        let num_rows = self.rows.len();
        if num_rows == 0 {
            return RSEAT_NONE;
        }
        for i in 0..num_rows {
            let r = (self.find_counter as usize + i) % num_rows;
            let num_seats = self.rows[r].num_seats as usize;
            if num_seats == 0 || self.rows[r].wagon != wagon {
                continue;
            }
            for j in 0..num_seats {
                let s = (self.find_counter as usize + j) % num_seats;
                if self.rows[r].states.get(s).copied() == Some(RSEAT_FREE) {
                    let seat_id = self.rows[r].first_seat + s as u32;
                    let side_ok = match pos {
                        None => true,
                        Some(p) => {
                            let sz = self.get_seat_pos(seat_id).z;
                            (p.z < dist && sz < dist) || (p.z > dist && sz > dist)
                        }
                    };
                    if side_ok {
                        self.find_counter = self.find_counter.wrapping_add(1);
                        return seat_id;
                    }
                }
            }
        }
        RSEAT_NONE
    }

    pub fn reserve_seat(&mut self, seat: u32, who: PersonId) -> bool {
        for row in &mut self.rows {
            if seat >= row.first_seat && seat < row.first_seat.saturating_add(row.num_seats) {
                let s = (seat - row.first_seat) as usize;
                if row.states.get(s).copied() == Some(RSEAT_FREE) {
                    row.states[s] = RSEAT_RESERVED;
                    row.owners[s] = Some(who);
                    return true;
                }
            }
        }
        false
    }

    pub fn full_seat(&mut self, seat: u32, who: PersonId) -> bool {
        for row in &mut self.rows {
            if seat >= row.first_seat && seat < row.first_seat.saturating_add(row.num_seats) {
                let s = (seat - row.first_seat) as usize;
                if row.owners.get(s).copied() == Some(Some(who)) {
                    return match row.states.get(s).copied() {
                        Some(RSEAT_FREE) | Some(RSEAT_RESERVED) => {
                            row.states[s] = RSEAT_TAKEN;
                            true
                        }
                        Some(RSEAT_TAKEN) => true,
                        _ => false,
                    };
                }
            }
        }
        false
    }

    pub fn empty_seat(&mut self, seat: u32, who: PersonId) -> bool {
        for row in &mut self.rows {
            if seat >= row.first_seat && seat < row.first_seat.saturating_add(row.num_seats) {
                let s = (seat - row.first_seat) as usize;
                if row.owners.get(s).copied() == Some(Some(who)) {
                    row.states[s] = RSEAT_FREE;
                    row.owners[s] = None;
                    return true;
                }
            }
        }
        false
    }
}

/// Railway entry pair (`rail_entry`, `C_railway.h`).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct RailEntry {
    pub inner_pos: Vec3,
    pub outer_pos: Vec3,
}

/// Railway entries list (`rail_entries`, `C_railway.h`).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct RailEntries {
    pub entries: Vec<RailEntry>,
}

impl RailEntries {
    pub fn add_entry(&mut self, entry: RailEntry) {
        self.entries.push(entry);
    }

    pub fn destroy(&mut self) {
        self.entries.clear();
    }
}

/// Railway doors controller (`rail_doors`, `C_railway.h`).
#[derive(Debug, Clone, PartialEq)]
pub struct RailDoors {
    pub leaves_right: Vec<FrameId>,
    pub leaves_left: Vec<FrameId>,
    pub state: i32,
    pub axis: Vec3,
    pub rot_right: Quat,
    pub rot_left: Quat,
    pub angle: f32,
    pub speed: f32,
    pub max_angle: f32,
}

impl Default for RailDoors {
    fn default() -> Self {
        Self {
            leaves_right: Vec::new(),
            leaves_left: Vec::new(),
            state: RDOORS_CLOSED,
            axis: Vec3::UNIT_Y,
            rot_right: Quat::IDENTITY,
            rot_left: Quat::IDENTITY,
            angle: 0.0,
            speed: 1.0,
            max_angle: FRAC_PI_2,
        }
    }
}

impl RailDoors {
    pub fn init(&mut self) {
        self.leaves_right.clear();
        self.leaves_left.clear();
        self.angle = 0.0;
        self.max_angle = FRAC_PI_2;
        self.speed = 1.0;
        self.axis = Vec3::UNIT_Y;
        self.state = RDOORS_CLOSED;
    }

    pub fn destroy(&mut self) {
        self.leaves_right.clear();
        self.leaves_left.clear();
    }

    pub fn add_frame(&mut self, frm: FrameId, right_side: bool) {
        if right_side {
            self.leaves_right.push(frm);
        } else {
            self.leaves_left.push(frm);
        }
    }

    pub fn open(&mut self) {
        if self.state != RDOORS_OPEN {
            self.state = RDOORS_OPENING;
        }
    }

    pub fn close(&mut self) {
        if self.state != RDOORS_CLOSED {
            self.state = RDOORS_CLOSING;
        }
    }

    pub fn tick(&mut self, time: u32) {
        match self.state {
            RDOORS_OPENING => {
                self.angle += self.speed * (time as f32 * 0.001);
                if self.angle >= FRAC_PI_2 {
                    self.angle = FRAC_PI_2;
                    self.state = RDOORS_OPEN;
                }
            }
            RDOORS_CLOSING => {
                self.angle -= self.speed * (time as f32 * 0.001);
                if self.angle <= 0.0 {
                    self.angle = 0.0;
                    self.state = RDOORS_CLOSED;
                }
            }
            _ => {}
        }
    }

    pub fn place(&mut self, world: &mut RailWorld) {
        self.rot_right.make(self.axis, -self.angle);
        self.rot_left.make(self.axis, self.angle);
        for &fid in &self.leaves_right {
            if let Some(f) = world.frames.get_mut(&fid) {
                f.rot = self.rot_right;
            }
        }
        for &fid in &self.leaves_left {
            if let Some(f) = world.frames.get_mut(&fid) {
                f.rot = self.rot_left;
            }
        }
    }
}

/// Breakable railway window (`rail_window`, `C_railway.h`).
#[derive(Debug, Clone, PartialEq)]
pub struct RailWindow {
    pub state: i32,
    pub frame: FrameId,
    pub wagon_num: i32,
    pub cracked_mesh_active: bool,
}

impl RailWindow {
    pub fn new(frame: FrameId, wagon_num: i32) -> Self {
        Self {
            state: RWINDOW_WHOLE,
            frame,
            wagon_num,
            cracked_mesh_active: false,
        }
    }

    pub fn restore(&mut self, world: &mut RailWorld) {
        self.state = RWINDOW_WHOLE;
        self.cracked_mesh_active = false;
        world.set_frame_on(self.frame, true);
    }

    pub fn hit(&mut self, pos: Vec3, world: &mut RailWorld) {
        match self.state {
            RWINDOW_CRACKED => {
                world.broken_glass_events.push(BrokenGlassEvent {
                    frame: self.frame,
                    pos,
                    sound_file: "lustr1.wav".to_string(),
                });
                self.state = RWINDOW_BROKEN;
                world.set_frame_on(self.frame, false);
            }
            RWINDOW_WHOLE => {
                self.cracked_mesh_active = true;
                self.state = RWINDOW_CRACKED;
                world.set_frame_on(self.frame, false);
            }
            _ => {}
        }
    }
}

/// Railway window glass collection (`rail_glass`, `C_railway.h`).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct RailGlass {
    pub windows: Vec<RailWindow>,
    pub material_initialized: bool,
}

impl RailGlass {
    pub fn add_window(&mut self, win: RailWindow) {
        self.windows.push(win);
    }

    pub fn game_init(&mut self) {
        if !self.windows.is_empty() {
            self.material_initialized = true;
        }
    }

    pub fn game_done(&mut self, world: &mut RailWorld) {
        for win in &mut self.windows {
            win.restore(world);
        }
        self.windows.clear();
        self.material_initialized = false;
    }
}

/// Collected dummy descriptor (`raildummy`, `C_railway.h`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RailDummy {
    pub dummy_type: i32,
    pub num: i32,
    pub side: i32,
    pub frame: FrameId,
}

/// Railway projector light attachment (`S_rail_light`, `C_railway.h`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RailLight {
    pub pos: Vec3,
    pub rot: Quat,
    pub frame: FrameId,
    pub parent: FrameId,
}

/// Passenger or driver inside a railway vehicle (`S_rail_human`, `C_railway.h`).
#[derive(Debug, Clone, PartialEq)]
pub struct RailHuman {
    pub id: PersonId,
    pub state: i32,
    pub frame_model: Option<FrameId>,
    pub should_keep_sitting: i32,
    pub animation_number: i32,
    pub new_animation_number: i32,
    pub wagon_index: u32,
    pub seat_index: i32,
    pub anim_running: bool,
    pub target_position: Vec3,
    pub look_target: Vec3,
    pub fear: Timer,
    pub old_state: i32,
    pub old_animation_number: i32,
    pub collision_id: Option<CollId>,
    pub is_driver: bool,
}

impl RailHuman {
    pub fn new(id: PersonId, is_driver: bool) -> Self {
        let mut fear = Timer::default();
        fear.reset(0);
        Self {
            id,
            state: RH_DEAD,
            frame_model: None,
            should_keep_sitting: 0,
            animation_number: -1,
            new_animation_number: RANIM_BREATH,
            wagon_index: 0,
            seat_index: -1,
            anim_running: false,
            target_position: Vec3::ZERO,
            look_target: Vec3::UNIT_Z,
            fear,
            old_state: RH_DEAD,
            old_animation_number: -1,
            collision_id: None,
            is_driver,
        }
    }

    pub fn is_woman(&self, world: &RailWorld) -> bool {
        let Some(fid) = self.frame_model else {
            return false;
        };
        let Some(back) = world.find_child_frame(fid, "back1", ENUMF_ALL) else {
            return false;
        };
        if let Some(bf) = world.frames.get(&back) {
            let prop = bf.property.as_bytes();
            if prop.len() > 3 && prop[0].to_ascii_uppercase() == b'B' {
                return true;
            }
        }
        false
    }

    pub fn set_anim(&mut self, time: u32, world: &mut RailWorld) {
        if self.anim_running && time > 0 {
            self.anim_running = false;
        }
        if let Some(fid) = self.frame_model {
            world.update_frame(fid);
        }
        self.animation_number = self.new_animation_number;
    }

    /// Faithful `S_rail_human::Kill` (`C_railway.cpp:419`).
    /// Returns `true` if `tram.unlock()` should be invoked by caller.
    pub fn kill(&mut self, world: &mut RailWorld) -> bool {
        if self.state == RH_PANIC {
            self.state = self.old_state;
        }
        let mut should_unlock = false;
        match self.state {
            RH_CHOOSE_ENTRY | RH_TO_ENTRY | RH_TURN_TO_DOOR | RH_BOARD_ANIM | RH_WALK_IN
            | RH_LINK | RH_STAND_UP | RH_TO_EXIT | RH_TURN_TO_EXIT | RH_ALIGHT_ANIM
            | RH_WALK_OUT | RH_UNLINK | RH_WALK_AWAY => {
                should_unlock = true;
                self.new_animation_number = world.rnd_int(5) + RANIM_SMRT_STOJ;
            }
            RH_FIND_SEAT | RH_TO_SEAT | RH_SIT_DOWN => {
                self.new_animation_number = world.rnd_int(5) + RANIM_SMRT_STOJ;
            }
            RH_SITTING | RH_SCARED_SITTING => {
                self.new_animation_number = world.rnd_int(2) + RANIM_SMRT_ZIDLE;
            }
            RH_DRIVER => {
                self.new_animation_number = world.rnd_int(2) + RANIM_STROJ_TRAM_SMRT;
            }
            _ => {}
        }
        self.state = RH_DYING;
        self.set_anim(1, world);
        should_unlock
    }

    /// Faithful `S_rail_human::DoPanic` (`C_railway.cpp:494`).
    pub fn do_panic(&mut self, time: u32, world: &mut RailWorld) {
        match self.state {
            RH_FIND_SEAT | RH_TO_SEAT | RH_SIT_DOWN | RH_STAND_UP | RH_TO_EXIT
            | RH_TURN_TO_EXIT | RH_ALIGHT_ANIM | RH_WALK_OUT | RH_UNLINK => {
                self.old_state = self.state;
                self.state = RH_PANIC;
                self.new_animation_number = world.rnd_int(6) + RANIM_PANIKA_STOJ;
                self.old_animation_number = self.animation_number;
                self.fear.reset(time);
                self.set_anim(1, world);
            }
            RH_SITTING => {
                self.state = RH_SCARED_SITTING;
                self.new_animation_number = world.rnd_int(2) + RANIM_SED_PANIKA;
                self.fear.reset(time);
                self.set_anim(1, world);
            }
            _ => {}
        }
    }

    /// Faithful `S_rail_human::Done` (`C_railway.cpp:477`).
    pub fn done(&mut self, world: &mut RailWorld) {
        if let Some(cid) = self.collision_id.take() {
            world.dyn_erase(cid);
        }
    }
}

// ============================================================================
// Railway Enumeration Callbacks (`cbEnumDummies`, `cbEnumDummiesVagons`, `cbEnumDestroy`)
// ============================================================================

/// Faithful port of `cbEnumDummies` (`game/vehicles/C_railway.cpp:3828`, VA `0x00493a00`, RVA `0x93a00`).
///
/// Inspects a frame's property string and appends matching `RAIL_COLL`, `[DEFORM GLASS]`,
/// `RAIL_ENTRY<num>_S/E`, `RAIL_ROW<num>_S/E`, or `RAIL_DOOR<num>_R/L` descriptors into `dummies`.
pub fn cb_enum_dummies(frm: &SimFrame, dummies: &mut Vec<RailDummy>) -> u32 {
    let name = frm.property.as_str();
    if name == "RAIL_COLL" {
        dummies.push(RailDummy {
            dummy_type: RDUMMY_COLL,
            num: 0,
            side: 0,
            frame: frm.id,
        });
        return I3DENUMRET_OK;
    }
    if name == "[DEFORM GLASS]" {
        dummies.push(RailDummy {
            dummy_type: RDUMMY_GLASS,
            num: 0,
            side: 0,
            frame: frm.id,
        });
        return I3DENUMRET_OK;
    }

    let bytes = name.as_bytes();
    let len = bytes.len();

    // Helper matching the exact VC6 scan: prefix match, then scan from `prefix.len() + 1` for '_',
    // parse `atoi` on `bytes[prefix.len()..j]`, and inspect `bytes[j + 1]`.
    let try_parse = |prefix: &[u8], dummy_type: i32, side0: u8, side1: u8| -> Option<RailDummy> {
        let plen = prefix.len();
        if len <= plen + 1 || !bytes.starts_with(prefix) {
            return None;
        }
        let mut j = plen + 1;
        while j < len && bytes[j] != b'_' {
            j += 1;
        }
        if j >= len {
            return None;
        }
        let num = c_atoi(&bytes[plen..j]);
        let k = j + 1;
        if k >= len {
            return None;
        }
        let side = if bytes[k] == side0 {
            0
        } else if bytes[k] == side1 {
            1
        } else {
            return None;
        };
        Some(RailDummy {
            dummy_type,
            num,
            side,
            frame: frm.id,
        })
    };

    if let Some(rd) = try_parse(b"RAIL_ENTRY", RDUMMY_ENTRY, b'S', b'E') {
        dummies.push(rd);
        return I3DENUMRET_OK;
    }
    if let Some(rd) = try_parse(b"RAIL_ROW", RDUMMY_ROW, b'S', b'E') {
        dummies.push(rd);
        return I3DENUMRET_OK;
    }
    if let Some(rd) = try_parse(b"RAIL_DOOR", RDUMMY_DOOR, b'R', b'L') {
        dummies.push(rd);
        return I3DENUMRET_OK;
    }
    I3DENUMRET_OK
}

/// Faithful port of `cbEnumDummiesVagons` (`game/vehicles/C_railway.cpp:3982`, VA `0x00494590`, RVA `0x94590`).
///
/// Collects `[DEFORM GLASS]` window dummies from a wagon frame.
pub fn cb_enum_dummies_vagons(frm: &SimFrame, dummies: &mut Vec<RailDummy>) -> u32 {
    if frm.property != "[DEFORM GLASS]" {
        return I3DENUMRET_OK;
    }
    dummies.push(RailDummy {
        dummy_type: RDUMMY_GLASS,
        num: 0,
        side: 0,
        frame: frm.id,
    });
    I3DENUMRET_OK
}

/// Faithful port of `cbEnumDestroy` (`game/vehicles/C_railway.cpp:4063`, VA `0x00494cc0`, RVA `0x94cc0`).
///
/// Releases an enumerated frame and returns `I3DENUMRET_OK`.
pub fn cb_enum_destroy(frm: &mut SimFrame) -> u32 {
    frm.released = true;
    I3DENUMRET_OK
}

// ============================================================================
// Parameter Structs for Clean Signatures (zero clippy::too_many_arguments)
// ============================================================================

/// Parameters for `C_railway::Collision` (`game/vehicles/C_railway.cpp:2671`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CollisionEvent {
    pub other_actor: ActorId,
    pub hit_pos: Vec3,
    pub vel: Vec3,
    pub normal: Vec3,
    pub mass: f32,
    pub frame: Option<FrameId>,
}

/// Query parameters for `C_railway::IsPossibleColl` (`game/vehicles/C_railway.cpp:2740`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PossibleCollQuery {
    pub actor_id: ActorId,
    pub act_pos: Vec3,
    pub act_move: Vec3,
    pub radius: f32,
}

/// Output of `C_railway::IsPossibleColl`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PossibleCollHit {
    pub dist: f32,
    pub coll_actor: ActorId,
}

/// Parameters for `C_railway::Hit` (`game/vehicles/C_railway.cpp:3237`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HitEvent {
    pub hit_type: i32,
    pub v1: Vec3,
    pub v2: Vec3,
    pub v3: Vec3,
    pub damage: f32,
    pub attacker: Option<ActorId>,
    pub part: u32,
    pub frame: Option<FrameId>,
}

/// Curve sample for `C_railway::PreduceMovement` (`gcol_CurveSphereStruct`).
#[derive(Debug, Clone, Copy, PartialEq)]
struct CurveSpherePoint {
    pos: Vec3,
    t: f32,
}

// ============================================================================
// `C_railway` Core Port (12 member functions + 3 callbacks above = 15 total)
// ============================================================================

/// Behavioral parity state for `C_railway` (`game/vehicles/C_railway.h`, `.cpp`).
#[derive(Debug, Clone)]
pub struct RailwayCore {
    pub base: ActorBase,
    pub node_dir: Vec3,
    pub back_nodes: Vec<u32>,
    pub back_dist: f32,
    pub front_pos: Vec3,
    pub back_pos: Vec3,
    pub forward_nodes: Vec<u32>,
    pub wagon_angles: Vec<f32>,
    pub wagon_pos: Vec<Vec3>,
    pub wagon_dirs: Vec<Vec3>,
    pub wagon_frames: Vec<Option<FrameId>>,
    pub pos_deltas: Vec<Vec3>,
    pub dir_deltas: Vec<Vec3>,
    pub safe_speed: f32,
    pub drive_speed: f32,
    pub state_time: u32,
    pub rlw_state: u32,
    pub saved_rlw_state: u32,
    pub rlw_flags: u32,
    pub colls: Vec<CollId>,
    pub dummy_colls: Vec<CollId>,
    pub dyn_colls: Vec<Vec<CollId>>,
    pub person_colls: Vec<CollId>,
    pub inv_matrices: Vec<Mat4>,
    pub horn_timer: Timer,
    pub ahead: Option<ActorId>,
    pub coll_frame: Option<FrameId>,
    pub coll_matrix: Mat4,
    pub num_wagons: usize,
    pub vehicle_length: f32,
    pub wagon_length: f32,
    pub max_speed: f32,
    pub acceleration: f32,
    pub vehicle_mass: f32,
    pub inv_mass: f32,
    pub brake_dist: f32,
    pub inv_inertia: f32,
    pub move_velocity: Vec3,
    pub metro: bool,
    pub collided: bool,
    /// `Some(true)` -> `semaphore_phase_x`, `Some(false)` -> `semaphore_phase_z`.
    pub semaphore_axis_x: Option<bool>,
    pub entries: RailEntries,
    pub doors: RailDoors,
    pub glass: RailGlass,
    pub seats: RailSeats,
    pub persons: Vec<RailHuman>,
    pub inner_entry_objects: Vec<UsingObjectEntry>,
    pub outer_entry_objects: Vec<UsingObjectEntry>,
    pub lights: Vec<RailLight>,
    pub lock_count: u32,
    pub sounds: [Option<FrameId>; 3],
    pub extra_sound: Option<FrameId>,
    pub sound_ids: [i32; 3],
    pub visibility: i32,
    pub material: i32,
    pub driver: RailHuman,
    pub center_z: f32,
    pub bound: BVolume,
}

impl RailwayCore {
    /// Matches `C_railway::C_railway()` (`game/vehicles/C_railway.cpp:1032`).
    pub fn new(actor_id: ActorId) -> Self {
        let vehicle_mass = 10000.0;
        Self {
            base: ActorBase::new(actor_id, ACTOR_RAILWAY),
            node_dir: Vec3::ZERO,
            back_nodes: Vec::new(),
            back_dist: 0.0,
            front_pos: Vec3::ZERO,
            back_pos: Vec3::ZERO,
            forward_nodes: Vec::new(),
            wagon_angles: Vec::new(),
            wagon_pos: Vec::new(),
            wagon_dirs: Vec::new(),
            wagon_frames: Vec::new(),
            pos_deltas: Vec::new(),
            dir_deltas: Vec::new(),
            safe_speed: 0.0,
            drive_speed: 0.0,
            state_time: 10000,
            rlw_state: RLW_DRIVE,
            saved_rlw_state: RLW_DRIVE,
            rlw_flags: 0,
            colls: Vec::new(),
            dummy_colls: Vec::new(),
            dyn_colls: Vec::new(),
            person_colls: Vec::new(),
            inv_matrices: Vec::new(),
            horn_timer: Timer::default(),
            ahead: None,
            coll_frame: None,
            coll_matrix: Mat4::IDENTITY,
            num_wagons: 1,
            vehicle_length: 8.0,
            wagon_length: 17.0,
            max_speed: 12.5,
            acceleration: 3.0,
            vehicle_mass,
            inv_mass: 1.0 / vehicle_mass,
            brake_dist: 0.0,
            inv_inertia: 0.0,
            move_velocity: Vec3::ZERO,
            metro: false,
            collided: false,
            semaphore_axis_x: None,
            entries: RailEntries::default(),
            doors: RailDoors::default(),
            glass: RailGlass::default(),
            seats: RailSeats::default(),
            persons: Vec::new(),
            inner_entry_objects: Vec::new(),
            outer_entry_objects: Vec::new(),
            lights: Vec::new(),
            lock_count: 0,
            sounds: [None, None, None],
            extra_sound: None,
            sound_ids: [0, 0, 0],
            visibility: RAILVIS_SHOWN,
            material: 0,
            driver: RailHuman::new(0, true),
            center_z: 0.0,
            bound: BVolume::default(),
        }
    }

    /// Faithful port of `C_railway::Init` (`game/vehicles/C_railway.cpp:1066`, VA `0x004868c0`, RVA `0x868c0`).
    ///
    /// Accepts only `FRAME_MODEL` frames (rejects non-model frames immediately), then delegates
    /// to `C_actor::Init`.
    pub fn init(&mut self, frm: Option<FrameId>, world: &mut RailWorld) -> bool {
        if let Some(fid) = frm {
            match world.frames.get(&fid) {
                Some(f) if f.frame_type != FRAME_MODEL => return false,
                None => return false,
                _ => {}
            }
        }
        self.base.init(frm, world)
    }

    /// Faithful port of `C_railway::GetActorSpeed` (`game/vehicles/C_railway.cpp:5157`, VA `0x00498a80`, RVA `0x98a80`).
    ///
    /// Returns the vehicle's frame forward direction scaled by `drive_speed`.
    pub fn get_actor_speed(&self, world: &RailWorld) -> Vec3 {
        let dir = self
            .base
            .frame
            .and_then(|fid| world.frames.get(&fid))
            .map_or(Vec3::ZERO, SimFrame::get_dir);
        dir * self.drive_speed
    }

    /// Faithful port of `C_railway::GetBoundPoints2D` (`game/vehicles/C_railway.cpp:4988`, VA `0x00498180`, RVA `0x98180`).
    ///
    /// Emits the 2D XZ outline polygon of the main frame and all wagons, expanded by `0.5` m
    /// on each side in local space and transformed by each frame's world matrix.
    pub fn get_bound_points_2d(
        &self,
        points: &mut Vec<Vec2>,
        _frm: Option<FrameId>,
        world: &RailWorld,
    ) -> bool {
        let mut ok = self.base.frame.is_some();
        for w_opt in &self.wagon_frames {
            if w_opt.is_some() && *w_opt == self.base.frame {
                ok = true;
            }
        }
        if !ok {
            return false;
        }
        let Some(main_fid) = self.base.frame else {
            return false;
        };
        let Some(main_f) = world.frames.get(&main_fid) else {
            return false;
        };
        let main_bvol = main_f.hr_bvol;
        let main_mat = main_f.world_matrix;

        let push_corner = |pts: &mut Vec<Vec2>, local: Vec3, mat: &Mat4| {
            let w = local.mul_mat4(mat);
            pts.push(Vec2::new(w.x, w.z));
        };

        // Main frame: back-left, front-left, front-right
        push_corner(
            points,
            Vec3::new(main_bvol.bbox.min.x - 0.5, main_bvol.bbox.min.y, main_bvol.bbox.min.z - 0.5),
            &main_mat,
        );
        push_corner(
            points,
            Vec3::new(main_bvol.bbox.min.x - 0.5, main_bvol.bbox.min.y, main_bvol.bbox.max.z + 0.5),
            &main_mat,
        );
        push_corner(
            points,
            Vec3::new(main_bvol.bbox.max.x + 0.5, main_bvol.bbox.min.y, main_bvol.bbox.max.z + 0.5),
            &main_mat,
        );

        // Wagons forward: front-left, front-right
        for i in 0..self.num_wagons {
            if let Some(wf) = self
                .wagon_frames
                .get(i)
                .copied()
                .flatten()
                .and_then(|fid| world.frames.get(&fid))
            {
                let b = wf.hr_bvol.bbox;
                let m = wf.world_matrix;
                push_corner(points, Vec3::new(b.min.x - 0.5, b.min.y, b.max.z + 0.5), &m);
                push_corner(points, Vec3::new(b.max.x + 0.5, b.min.y, b.max.z + 0.5), &m);
            }
        }

        // Wagons reverse: back-right, back-left
        for i in (0..self.num_wagons).rev() {
            if let Some(wf) = self
                .wagon_frames
                .get(i)
                .copied()
                .flatten()
                .and_then(|fid| world.frames.get(&fid))
            {
                let b = wf.hr_bvol.bbox;
                let m = wf.world_matrix;
                push_corner(points, Vec3::new(b.max.x + 0.5, b.min.y, b.min.z - 0.5), &m);
                push_corner(points, Vec3::new(b.min.x - 0.5, b.min.y, b.min.z - 0.5), &m);
            }
        }

        // Main frame: back-right
        push_corner(
            points,
            Vec3::new(main_bvol.bbox.max.x + 0.5, main_bvol.bbox.min.y, main_bvol.bbox.min.z - 0.5),
            &main_mat,
        );

        true
    }

    /// Faithful port of `C_railway::SaveGameSave` (`game/vehicles/C_railway.cpp:4742`, VA `0x00496e50`, RVA `0x96e50`).
    ///
    /// Writes the 13-byte `C_actor` savegame header followed by the exact 80-byte railway payload.
    pub fn save_game_save(&self, out: &mut Vec<u8>, world: &RailWorld) -> bool {
        if !self.base.save_game_save(out, world) {
            return false;
        }
        out.extend_from_slice(&RAILWAY_SAVEGAME_VERSION.to_le_bytes());
        write_vec3_le(out, self.base.pos);
        write_vec3_le(out, self.base.dir);
        write_vec3_le(out, self.move_velocity);
        out.extend_from_slice(&self.safe_speed.to_le_bytes());
        out.extend_from_slice(&self.drive_speed.to_le_bytes());
        out.extend_from_slice(&self.max_speed.to_le_bytes());
        out.extend_from_slice(&self.acceleration.to_le_bytes());
        out.extend_from_slice(&self.brake_dist.to_le_bytes());
        out.extend_from_slice(&self.state_time.to_le_bytes());
        out.extend_from_slice(&self.rlw_state.to_le_bytes());
        out.extend_from_slice(&self.rlw_flags.to_le_bytes());
        out.extend_from_slice(&self.visibility.to_le_bytes());
        let first_node = self.back_nodes.first().copied().unwrap_or(0);
        out.extend_from_slice(&first_node.to_le_bytes());
        true
    }

    /// Faithful port of `C_railway::SaveGameLoad` (`game/vehicles/C_railway.cpp:4766`, VA `0x00496f80`, RVA `0x96f80`).
    ///
    /// Restores the `C_actor` header and 80-byte railway payload, rebuilds the rail route vectors,
    /// places the vehicle onto the track, updates its frame, and re-binds the semaphore axis if
    /// in `RLW_SIGNAL_SLOW`.
    pub fn save_game_load(&mut self, buf: &[u8], off: &mut usize, world: &mut RailWorld) -> bool {
        if !self.base.save_game_load(buf, off, world) {
            return false;
        }
        let Some(version) = read_i32_le(buf, off) else {
            return false;
        };
        if version != RAILWAY_SAVEGAME_VERSION {
            return false;
        }
        let Some(pos) = read_vec3_le(buf, off) else {
            return false;
        };
        let Some(dir) = read_vec3_le(buf, off) else {
            return false;
        };
        let Some(move_velocity) = read_vec3_le(buf, off) else {
            return false;
        };
        let Some(safe_speed) = read_f32_le(buf, off) else {
            return false;
        };
        let Some(drive_speed) = read_f32_le(buf, off) else {
            return false;
        };
        let Some(max_speed) = read_f32_le(buf, off) else {
            return false;
        };
        let Some(acceleration) = read_f32_le(buf, off) else {
            return false;
        };
        let Some(brake_dist) = read_f32_le(buf, off) else {
            return false;
        };
        let Some(state_time) = read_u32_le(buf, off) else {
            return false;
        };
        let Some(rlw_state) = read_u32_le(buf, off) else {
            return false;
        };
        let Some(rlw_flags) = read_u32_le(buf, off) else {
            return false;
        };
        // Original VC6 slip: reads saved visibility into the local `version` without modifying `self.visibility`.
        let Some(_saved_visibility) = read_i32_le(buf, off) else {
            return false;
        };
        let Some(mut index) = read_u32_le(buf, off) else {
            return false;
        };

        self.base.pos = pos;
        self.base.dir = dir.normalized();
        self.move_velocity = move_velocity;
        self.safe_speed = safe_speed;
        self.drive_speed = drive_speed;
        self.max_speed = max_speed;
        self.acceleration = acceleration;
        self.brake_dist = brake_dist;
        self.state_time = state_time;
        self.rlw_state = rlw_state;
        self.rlw_flags = rlw_flags;

        self.node_dir.zero();
        self.front_pos = self.base.dir * (self.vehicle_length * 0.5) + self.base.pos;
        self.back_pos = self.base.pos - self.base.dir * (self.vehicle_length * 0.5);
        self.back_nodes.clear();
        self.forward_nodes.clear();

        let valid_node = world
            .web_path
            .nodes
            .get(index as usize)
            .is_some_and(|n| (n.flags & (WEBF_RAIL | WEBF_STOP)) != 0);
        if !valid_node {
            if let Some(near) =
                world
                    .web_path
                    .get_near_node(self.base.pos, -1.0, WEBF_RAIL | WEBF_STOP)
            {
                index = near as u32;
            }
        }
        if (index as usize) < world.web_path.nodes.len() {
            self.back_nodes.push(index);
            self.create_back_vector(self.front_pos, world);
            self.create_forward_vector(index, self.brake_dist + 5.0, world);
            self.place(1, world);
        }

        if let Some(fid) = self.base.frame {
            if let Some(f) = world.frames.get_mut(&fid) {
                f.pos = self.base.pos;
                f.set_dir(self.base.dir, 0.0);
            }
            world.update_frame(fid);
        }

        if self.rlw_state == RLW_SIGNAL_SLOW {
            let fdir = self
                .base
                .frame
                .and_then(|fid| world.frames.get(&fid))
                .map_or(self.base.dir, SimFrame::get_dir);
            self.semaphore_axis_x = Some(fdir.z.abs() < fdir.x.abs());
        }
        true
    }

    /// Faithful port of `C_railway::IsPossibleColl` (`game/vehicles/C_railway.cpp:2740`, VA `0x0048d890`, RVA `0x8d890`).
    ///
    /// Tests a moving sphere against the vehicle's bounding sphere and sub-spheres along its
    /// length, then each wagon's bounding sphere and sub-spheres.
    pub fn is_possible_coll(&self, query: &PossibleCollQuery) -> Option<PossibleCollHit> {
        let act_sphere = MovingSphere {
            pos: query.act_pos,
            delta: query.act_move,
            radius: query.radius,
        };
        let move_vec = self.base.dir * (self.drive_speed * 6.0);
        let t_whole = test_sphere_sphere(
            act_sphere,
            MovingSphere {
                pos: self.base.pos,
                delta: move_vec,
                radius: self.wagon_length * 0.5,
            },
        );
        if (0.0..1.0).contains(&t_whole) {
            if (RLW_STOPPED..=RLW_SCHEDULE).contains(&self.rlw_state) && !self.metro {
                return Some(PossibleCollHit {
                    dist: t_whole,
                    coll_actor: self.base.actor_id,
                });
            }
            let num_spheres = (self.wagon_length * 0.3333) as u32;
            let mut best = 1.1_f32;
            let c = self.base.dir * (self.wagon_length * 0.5 - 1.5) + self.base.pos;
            for u in 0..num_spheres.saturating_sub(1) {
                let p = c - self.base.dir * (((u * 2) as f32 + 1.0) * 1.5);
                let t_sphere = test_sphere_sphere(
                    act_sphere,
                    MovingSphere {
                        pos: p,
                        delta: move_vec,
                        radius: 1.5,
                    },
                );
                if (0.0..1.0).contains(&t_sphere) && t_sphere < best {
                    best = t_sphere;
                }
            }
            if best != 1.1 {
                return Some(PossibleCollHit {
                    dist: best,
                    coll_actor: self.base.actor_id,
                });
            }
        }

        for u in 0..self.num_wagons {
            let Some(&w_dir) = self.wagon_dirs.get(u) else {
                continue;
            };
            let Some(&w_pos) = self.wagon_pos.get(u) else {
                continue;
            };
            let w_move = w_dir * self.drive_speed;
            let t_wagon = test_sphere_sphere(
                act_sphere,
                MovingSphere {
                    pos: w_pos,
                    delta: w_move,
                    radius: self.wagon_length * 0.5,
                },
            );
            if (0.0..1.0).contains(&t_wagon) {
                let num_wagon_spheres = (self.wagon_length * 0.3333) as u32;
                let c = w_dir * (self.wagon_length * 0.5 - 1.5) + w_pos;
                let mut wagon_best = 1.1_f32;
                for k in 0..num_wagon_spheres.saturating_sub(1) {
                    let p = c - w_dir * (((k * 2) as f32 + 1.0) * 1.5);
                    let t_sphere = test_sphere_sphere(
                        act_sphere,
                        MovingSphere {
                            pos: p,
                            delta: w_move,
                            radius: 1.5,
                        },
                    );
                    if (0.0..1.0).contains(&t_sphere) && t_sphere < wagon_best {
                        wagon_best = t_sphere;
                    }
                }
                if wagon_best != 1.1 {
                    return Some(PossibleCollHit {
                        dist: wagon_best,
                        coll_actor: self.base.actor_id,
                    });
                }
            }
        }
        None
    }

    /// Faithful port of `C_railway::Collision` (`game/vehicles/C_railway.cpp:2671`, VA `0x0048d530`, RVA `0x8d530`).
    ///
    /// A passenger struck outside the vehicle is handed back to traffic as a free pedestrian and
    /// forwarded to `don_ocas->Collision`; a car hitting the vehicle or a wagon with `vel^2 > 16`
    /// damages windows on that wagon within 3 m of the local hit point. Always returns `false`.
    pub fn collision(&mut self, event: &CollisionEvent, world: &mut RailWorld) -> bool {
        let mut index: i32 = -1;
        for (i, &cid) in self.colls.iter().enumerate().take(self.num_wagons + 1) {
            let c_frm = world.colls.get(&cid).and_then(|c| c.frame);
            if c_frm.is_some() && c_frm == event.frame {
                index = i as i32;
                break;
            }
        }

        if index == -1 {
            let mut u = 0usize;
            while u < self.persons.len() {
                if self.persons[u].frame_model.is_some()
                    && self.persons[u].frame_model == event.frame
                {
                    // Exact original slip: compares person_colls[k]->frame with self.base.frame.
                    let main_frm = self.base.frame;
                    let mut k = 0usize;
                    while k < self.person_colls.len() {
                        let pc_frm = world.colls.get(&self.person_colls[k]).and_then(|c| c.frame);
                        if main_frm.is_some() && pc_frm == main_frm {
                            let cid = self.person_colls.remove(k);
                            world.dyn_erase(cid);
                        } else {
                            k += 1;
                        }
                    }

                    let seat_idx = self.persons[u].seat_index;
                    let pid = self.persons[u].id;
                    if seat_idx >= 0 {
                        self.seats.empty_seat(seat_idx as u32, pid);
                    }
                    let mut person = self.persons.remove(u);
                    let model_fid = person.frame_model;
                    person.done(world);
                    if let Some(mfid) = model_fid {
                        world.free_persons.push(FreePersonRecord {
                            model_frame: mfid,
                            railway_actor: self.base.actor_id,
                            is_tram: false,
                        });
                    }
                    if let Some(don_id) = world.don_ocas_actor {
                        if let Some(don) = world.actors.get_mut(&don_id) {
                            don.received_collisions.push(RecordedActorCollision {
                                caller: event.other_actor,
                                hit_pos: event.hit_pos,
                                vel: event.vel,
                                normal: event.normal,
                                mass: event.mass,
                                frame: model_fid,
                            });
                        }
                    }
                    self.unlock();
                } else {
                    u += 1;
                }
            }
        } else {
            self.collided = true;
            let is_car = world
                .actors
                .get(&event.other_actor)
                .is_some_and(|a| a.actor_type == ACTOR_CAR);
            if is_car {
                let wm = self
                    .colls
                    .get(index as usize)
                    .and_then(|cid| world.colls.get(cid))
                    .and_then(|c| c.frame)
                    .and_then(|fid| world.frames.get(&fid))
                    .map_or(Mat4::IDENTITY, |f| f.world_matrix);
                let inv = wm.inverted();
                let local = event.hit_pos.mul_mat4(&inv);
                if event.vel.magnitude2() > 16.0 {
                    for win in &mut self.glass.windows {
                        let wpos = world
                            .frames
                            .get(&win.frame)
                            .map_or(Vec3::ZERO, |f| f.pos);
                        let dist = (wpos - local).magnitude();
                        if win.wagon_num == index && win.state != RWINDOW_BROKEN && dist < 3.0 {
                            win.hit(event.vel, world);
                        }
                    }
                }
            }
        }
        false
    }

    /// Faithful port of `C_railway::Hit` (`game/vehicles/C_railway.cpp:3237`, VA `0x00490b40`, RVA `0x90b40`).
    ///
    /// Handles `HIT_EXPLOSION` (killing passengers above 280 damage, cracking/breaking windows
    /// above 150/250) and `HIT_SHOT` (boarding-pedestrian hits, hierarchy raycasts against windows,
    /// vehicle metal structure, riding actors, seated passengers, and the driver -> `RLW_NO_DRIVER`).
    pub fn hit(&mut self, event: &HitEvent, world: &mut RailWorld) -> bool {
        match event.hit_type {
            HIT_EXPLOSION => {
                let pos = self.base.dir.normalized() * self.drive_speed + event.v1;
                if event.damage > 280.0 {
                    for i in 0..self.persons.len() {
                        let pf = self.persons[i].frame_model;
                        if let Some(j) = self.person_colls.iter().position(|cid| {
                            pf.is_some()
                                && world.colls.get(cid).and_then(|c| c.frame) == pf
                        }) {
                            let cid = self.person_colls.remove(j);
                            world.dyn_erase(cid);
                        }
                        let unlock_needed = self.persons[i].kill(world);
                        if unlock_needed {
                            self.unlock();
                        }
                    }
                }
                for win in &mut self.glass.windows {
                    if event.damage > 150.0 {
                        win.hit(pos, world);
                    }
                    if event.damage > 250.0 {
                        win.hit(pos, world);
                    }
                }
                for win in &self.glass.windows {
                    if win.state == RWINDOW_CRACKED {
                        world.set_frame_on(win.frame, true);
                    }
                }
                true
            }
            HIT_SHOT => {
                let mut did_hit = false;
                let player_riding_not_attacker = world.player_actor.and_then(|pid| {
                    let p = world.actors.get(&pid)?;
                    if p.car_actor == Some(self.base.actor_id) && event.attacker != Some(pid) {
                        p.frame
                    } else {
                        None
                    }
                });
                if let Some(pfid) = player_riding_not_attacker {
                    world.set_frame_on(pfid, true);
                }

                let mut wagon: i32 = -1;
                for (w, &cid) in self.colls.iter().enumerate().take(self.num_wagons + 1) {
                    let cf = world.colls.get(&cid).and_then(|c| c.frame);
                    if cf.is_some() && cf == event.frame {
                        wagon = w as i32;
                        break;
                    }
                }

                if wagon == -1 {
                    for slot in 0..self.person_colls.len() {
                        let pc_frm = world
                            .colls
                            .get(&self.person_colls[slot])
                            .and_then(|c| c.frame);
                        if pc_frm.is_some() && pc_frm == event.frame {
                            if slot < self.persons.len()
                                && self.persons[slot].frame_model == event.frame
                            {
                                let mut person = self.persons.remove(0);
                                if person.seat_index >= 0 {
                                    self.seats.empty_seat(person.seat_index as u32, person.id);
                                }
                                let model_fid = person.frame_model;
                                person.done(world);
                                if let Some(mfid) = model_fid {
                                    world.free_persons.push(FreePersonRecord {
                                        model_frame: mfid,
                                        railway_actor: self.base.actor_id,
                                        is_tram: false,
                                    });
                                    world.panic_models.push(mfid);
                                }
                                if let Some(don_id) = world.don_ocas_actor {
                                    if let Some(don) = world.actors.get_mut(&don_id) {
                                        don.received_hits.push(RecordedActorHit {
                                            hit_type: HIT_SHOT,
                                            dir: event.v1,
                                            pos: event.v2,
                                            normal: event.v3,
                                            damage: event.damage,
                                            attacker: event.attacker,
                                            part: HIT_PART_BODY,
                                            frame: model_fid,
                                        });
                                    }
                                }
                                self.unlock();
                                self.material = MAT_PASSENGER;
                                did_hit = true;
                            }
                            let cid = self.person_colls.remove(slot);
                            world.dyn_erase(cid);
                            break;
                        }
                    }
                }

                let mut ray_cursor = 0usize;
                for _ in 0..MAX_WALK_STEPS {
                    let Some(&hit_fid) = world.col_hierarchy_hits.get(ray_cursor) else {
                        break;
                    };
                    ray_cursor += 1;

                    let win_idx = self.glass.windows.iter().position(|w| {
                        w.wagon_num == wagon && w.state != RWINDOW_BROKEN && w.frame == hit_fid
                    });
                    if let Some(wi) = win_idx {
                        let pos = self.base.dir.normalized() * self.drive_speed + event.v1 * 0.1;
                        self.glass.windows[wi].hit(pos, world);
                        continue;
                    }

                    let mut cur_opt = Some(hit_fid);
                    let mut walk_steps = 0usize;
                    while !did_hit {
                        let Some(cur) = cur_opt else {
                            break;
                        };
                        if walk_steps >= MAX_WALK_STEPS {
                            break;
                        }
                        walk_steps += 1;

                        let frame_actor = world.frames.get(&cur).and_then(|f| f.actor_id);
                        if let Some(aid) = frame_actor {
                            let atype = if aid == self.base.actor_id {
                                ACTOR_RAILWAY
                            } else {
                                world.actors.get(&aid).map_or(0, |a| a.actor_type)
                            };
                            match atype {
                                ACTOR_RAILWAY => {
                                    self.material = MAT_METAL_STRUCTURE;
                                    did_hit = true;
                                    break;
                                }
                                ACTOR_PLAYER | ACTOR_HUMAN | ACTOR_UNKNOWN_7 | ACTOR_ENTITY => {
                                    if let Some(target) = world.actors.get_mut(&aid) {
                                        target.received_hits.push(RecordedActorHit {
                                            hit_type: HIT_SHOT,
                                            dir: event.v1,
                                            pos: event.v2,
                                            normal: event.v3,
                                            damage: event.damage,
                                            attacker: event.attacker,
                                            part: HIT_PART_BODY,
                                            frame: None,
                                        });
                                        self.material = target.material_id;
                                    }
                                    did_hit = true;
                                    break;
                                }
                                _ => {}
                            }
                        } else {
                            for i in 0..self.persons.len() {
                                if self.persons[i].frame_model == Some(cur) {
                                    let unlock_needed = self.persons[i].kill(world);
                                    if unlock_needed {
                                        self.unlock();
                                    }
                                    self.material = MAT_PASSENGER;
                                    did_hit = true;
                                    break;
                                }
                            }
                            if self.driver.frame_model == Some(cur) {
                                let unlock_needed = self.driver.kill(world);
                                if unlock_needed {
                                    self.unlock();
                                }
                                self.material = MAT_PASSENGER;
                                did_hit = true;
                                if self.rlw_state != RLW_NO_DRIVER {
                                    self.saved_rlw_state = self.rlw_state;
                                }
                                self.set_rlw_state(RLW_NO_DRIVER, world);
                                break;
                            }
                        }
                        if !did_hit {
                            let owner = world.frames.get(&cur).and_then(|f| f.owner_frame);
                            if owner.is_some() {
                                cur_opt = owner;
                            } else {
                                did_hit = true;
                            }
                        }
                    }
                    break;
                }

                for win in &self.glass.windows {
                    if win.state == RWINDOW_CRACKED {
                        world.set_frame_on(win.frame, true);
                    }
                }
                if let Some(pfid) = player_riding_not_attacker {
                    world.set_frame_on(pfid, false);
                }
                if wagon >= 0 {
                    self.do_panic(10000, wagon as u32, world);
                }
                did_hit
            }
            _ => true,
        }
    }

    /// Faithful port of `C_railway::GameInit` (`game/vehicles/C_railway.cpp:2070`, VA `0x0048a390`, RVA `0x8a390`).
    ///
    /// Sets up wagons, sounds, OBB collisions (with optional `DUMMY_COL`), initial rail path,
    /// bounding inertia, enumerated seats/entries/doors/glass, day/night lights, driver at `ridic`,
    /// seated passengers from a nearby traffic generator, crossing semaphores, and `rain_dummy`.
    pub fn game_init(&mut self, world: &mut RailWorld) {
        self.collided = false;
        world.salina_v_kine = false;
        self.base.game_init(world);

        self.metro = false;
        let main_file = self
            .base
            .frame
            .and_then(|fid| world.frames.get(&fid))
            .map(|f| f.file_name.clone())
            .unwrap_or_default();
        let model_base_name = basename_win(&main_file).to_string();
        if model_base_name == "metro.i3d" {
            self.metro = true;
        }

        self.node_dir.zero();
        let total = self.num_wagons + 1;
        self.wagon_angles = vec![0.0; total];
        self.wagon_angles[0] = world.rnd_f32() * PI;
        self.pos_deltas = vec![Vec3::ZERO; total];
        self.dir_deltas = vec![Vec3::ZERO; total];

        self.wagon_frames.clear();
        self.wagon_pos.clear();
        self.wagon_dirs.clear();
        if self.num_wagons > 0 {
            let main_name = self
                .base
                .frame
                .and_then(|fid| world.frames.get(&fid))
                .map(|f| f.name.clone())
                .unwrap_or_default();
            for i in 0..self.num_wagons {
                self.wagon_angles[i + 1] = world.rnd_f32() * PI;
                let wf_opt = world.open_or_get_model(&model_base_name);
                if let Some(wfid) = wf_opt {
                    let wp = self.base.pos + Vec3::new(0.0, ((i + 1) * 5) as f32, 0.0);
                    self.wagon_pos.push(wp);
                    self.wagon_dirs.push(self.base.dir);
                    if let Some(wf) = world.frames.get_mut(&wfid) {
                        wf.pos = self.base.pos;
                        wf.set_dir(self.base.dir, 0.0);
                        wf.name = format!("{main_name}_vagon{i}");
                        wf.actor_id = Some(self.base.actor_id);
                    }
                    world.update_frame(wfid);
                    world.set_frame_sector(wfid);
                    self.wagon_frames.push(Some(wfid));
                } else {
                    self.wagon_pos.push(Vec3::ZERO);
                    self.wagon_dirs.push(Vec3::UNIT_Z);
                    self.wagon_frames.push(None);
                }
            }
        }

        self.drive_speed = 0.0;
        self.safe_speed = self.max_speed;
        self.state_time = 10000;
        self.back_dist = (self.num_wagons + 1) as f32 * self.wagon_length + 30.0;
        self.base.dir.normalize();
        self.front_pos = self.base.pos + self.base.dir * (self.vehicle_length * 0.5);
        self.back_pos = self.base.pos - self.base.dir * (self.vehicle_length * 0.5);
        self.back_nodes.clear();
        self.forward_nodes.clear();

        self.sound_ids[RAILSND_ENGINE] = if self.metro { 0x9d } else { 0x9e };
        self.sound_ids[RAILSND_HORN] = if self.metro { 0x123 } else { 0xa0 };
        self.sound_ids[RAILSND_BROUSICKA] = 0xa1;

        for i in 0..3 {
            let mut sid_opt = world.buffered_sounds.remove(&(self.base.actor_id, i));
            if sid_opt.is_none() {
                let sid = world.create_frame(FRAME_SOUND, format!("rail_snd_{i}"));
                if world.construct_sound(sid, self.sound_ids[i]) {
                    sid_opt = Some(sid);
                } else {
                    world.release_frame(sid);
                }
            }
            if let Some(sid) = sid_opt {
                if let Some(s) = world.frames.get_mut(&sid).and_then(|f| f.sound.as_mut()) {
                    s.looping = false;
                }
                world.link_frame(sid, self.base.frame);
                world.set_sound_on(sid, true);
                world.update_frame(sid);
            }
            self.sounds[i] = sid_opt;
        }
        if let Some(eng) = self.sounds[RAILSND_ENGINE] {
            if let Some(s) = world.frames.get_mut(&eng).and_then(|f| f.sound.as_mut()) {
                s.looping = true;
            }
            world.update_frame(eng);
        }

        self.set_rlw_state(RLW_DRIVE, world);
        self.extra_sound = None;

        // Build vehicle & wagon collisions.
        self.colls.clear();
        self.inv_matrices = vec![Mat4::IDENTITY; total];
        self.coll_frame = self
            .base
            .frame
            .and_then(|fid| world.find_child_frame(fid, "DUMMY_COL", ENUMF_DUMMY));

        let mut main_coll = DynCollObject {
            coll_type: DYNCOLL_OBB,
            frame: self.base.frame,
            owner_actor: Some(self.base.actor_id),
            flags: DYNCOLLF_RAIL,
            ..DynCollObject::default()
        };

        if let Some(cfid) = self.coll_frame {
            if let Some(cf) = world.frames.get(&cfid) {
                let scale = cf.world_scale;
                let mut cm = cf.world_matrix;
                if scale.x.abs() > MRG_ZERO {
                    cm.set_row(0, cm.row(0) * (1.0 / scale.x));
                }
                if scale.y.abs() > MRG_ZERO {
                    cm.set_row(1, cm.row(1) * (1.0 / scale.y));
                }
                if scale.z.abs() > MRG_ZERO {
                    cm.set_row(2, cm.row(2) * (1.0 / scale.z));
                }
                self.coll_matrix = cm;
                self.inv_matrices[0] = cm.inverted();
                let mut b = cf.dummy_bbox;
                let ext = (b.max - b.min).mul_component(scale);
                let radius = ext.magnitude() * 0.5;
                b.min = b.min.mul_component(scale);
                b.max = b.max.mul_component(scale);
                main_coll.bbox = b;
                main_coll.bsphere = BSphere {
                    pos: cf.world_pos(),
                    radius,
                };
                main_coll.matrix = cm;
                main_coll.inv_matrix = self.inv_matrices[0];
            }
        } else if let Some(main_f) = self.base.frame.and_then(|fid| world.frames.get(&fid)) {
            let bvol = main_f.hr_bvol;
            let ws = main_f.world_scale;
            let mx = ws.x.max(ws.y.max(ws.z));
            let inv = main_f.world_matrix.inverted();
            self.inv_matrices[0] = inv;
            main_coll.bbox = bvol.bbox;
            main_coll.bsphere = BSphere {
                pos: bvol.bsphere.pos.mul_mat4(&main_f.world_matrix),
                radius: mx * bvol.bsphere.radius,
            };
            main_coll.matrix = main_f.world_matrix;
            main_coll.inv_matrix = inv;
        }
        let main_cid = world.dyn_insert(main_coll);
        if !self.metro {
            world.radar_add(main_cid, RAILWAY_RADAR_COLOR);
        }
        self.colls.push(main_cid);

        let main_mat = self
            .base
            .frame
            .and_then(|fid| world.frames.get(&fid))
            .map_or(Mat4::IDENTITY, |f| f.world_matrix);
        for i in 1..=self.num_wagons {
            let wfid_opt = self.wagon_frames.get(i - 1).copied().flatten();
            let mut w_coll = DynCollObject {
                coll_type: DYNCOLL_OBB,
                frame: wfid_opt,
                owner_actor: Some(self.base.actor_id),
                flags: DYNCOLLF_RAIL,
                ..DynCollObject::default()
            };
            if let Some(wf) = wfid_opt.and_then(|fid| world.frames.get(&fid)) {
                let bvol = wf.hr_bvol;
                let ws = wf.world_scale;
                let mx = ws.x.max(ws.y.max(ws.z));
                let inv = wf.world_matrix.inverted();
                self.inv_matrices[i] = inv;
                w_coll.bbox = bvol.bbox;
                w_coll.bsphere = BSphere {
                    pos: bvol.bsphere.pos.mul_mat4(&main_mat),
                    radius: mx * bvol.bsphere.radius,
                };
                w_coll.matrix = wf.world_matrix;
                w_coll.inv_matrix = inv;
            }
            let wcid = world.dyn_insert(w_coll);
            if !self.metro {
                world.radar_add(wcid, RAILWAY_RADAR_COLOR);
            }
            self.colls.push(wcid);
        }

        self.dyn_colls = vec![Vec::new(); total];

        if let Some(near) =
            world
                .web_path
                .get_near_node(self.base.pos, -1.0, WEBF_RAIL | WEBF_STOP)
        {
            self.back_nodes.push(near as u32);
            let delta = world.web_path.nodes[near].pos - self.front_pos;
            self.front_pos += delta;
            self.back_pos += delta;
        }
        self.create_back_vector(self.front_pos, world);
        self.place(1, world);

        if let Some(main_f) = self.base.frame.and_then(|fid| world.frames.get(&fid)) {
            let bvol = main_f.hr_bvol;
            self.center_z = (bvol.bbox.max.z - bvol.bbox.min.z) * 0.5 + bvol.bbox.min.z;
            let mean = ((bvol.bbox.max.x - bvol.bbox.min.x)
                + (bvol.bbox.max.y - bvol.bbox.min.y)
                + (bvol.bbox.max.z - bvol.bbox.min.z))
                / 3.0;
            let denom = mean * mean * self.vehicle_mass / 4.0;
            if denom.abs() > MRG_ZERO {
                self.inv_inertia = 1.0 / denom;
            }
            self.bound = bvol;
        }

        self.enumerate(world);
        self.seats.init(total);
        self.gen_entries();
        self.glass.game_init();

        self.lock_count = 0;
        self.visibility = RAILVIS_SHOWN;
        if let Some(fid) = self.base.frame {
            world.debustize_frame(fid);
        }
        for wf_opt in &self.wagon_frames {
            if let Some(wfid) = *wf_opt {
                world.debustize_frame(wfid);
            }
        }

        // Day / night lights setup.
        self.lights.clear();
        if world.night_mission {
            if world.game_effects > OPTION_LOW {
                let bvol = self.bound;
                let mut lp = Vec3::new(
                    (bvol.bbox.min.x + bvol.bbox.max.x) * 0.5,
                    (bvol.bbox.min.y + bvol.bbox.max.y) * 0.5,
                    (bvol.bbox.min.z + bvol.bbox.max.z) * 0.5,
                );
                if !self.metro {
                    lp.y -= 0.5;
                }
                let mut light_parents = Vec::new();
                if let Some(fid) = self.base.frame {
                    light_parents.push(fid);
                }
                for wf_opt in &self.wagon_frames {
                    if let Some(wfid) = *wf_opt {
                        light_parents.push(wfid);
                    }
                }
                for parent_fid in light_parents {
                    let lid = world.create_frame(FRAME_LIGHT, "rail_interior_light");
                    if let Some(lf) = world.frames.get_mut(&lid) {
                        lf.pos = lp;
                        lf.on = true;
                        if let Some(ls) = lf.light.as_mut() {
                            ls.light_type = I3DLIGHT_POINT;
                            ls.diffuse = Vec3::new(0.839, 0.757, 0.588);
                            ls.diffuse_power = 3.0;
                            ls.range_near = 1.0;
                            ls.range_far = 10.0;
                            ls.mode = I3DLIGHTMODE_VERTEX;
                            ls.in_primary_sector = true;
                        }
                    }
                    world.link_frame(lid, Some(parent_fid));
                    world.update_frame(lid);
                    self.enum_lights_for_frame(parent_fid, world);
                }
            }
        } else {
            if let Some(fid) = self.base.frame {
                self.enum_lights_for_frame(fid, world);
            }
            let wfs: Vec<FrameId> = self.wagon_frames.iter().copied().flatten().collect();
            for wfid in wfs {
                self.enum_lights_for_frame(wfid, world);
            }
        }

        // Driver at "ridic" dummy.
        let seat_opt = self
            .base
            .frame
            .and_then(|fid| world.find_child_frame(fid, "ridic", ENUMF_DUMMY));
        if let Some(seat_fid) = seat_opt {
            if let Some(model_fid) = world.open_or_get_model("pumpar01.I3D") {
                let (spos, srot) = world
                    .frames
                    .get(&seat_fid)
                    .map_or((Vec3::ZERO, Quat::IDENTITY), |f| (f.pos, f.rot));
                let driver_id = world.alloc_person_id();
                self.driver = RailHuman::new(driver_id, true);
                self.driver.frame_model = Some(model_fid);
                self.driver.should_keep_sitting = -1;
                self.driver.wagon_index = 0;
                self.driver.state = RH_DRIVER;
                world.link_frame(model_fid, self.base.frame);
                if let Some(mf) = world.frames.get_mut(&model_fid) {
                    mf.pos = spos;
                    mf.rot = srot;
                }
                world.update_frame(model_fid);
                if let Some(te) = world.find_child_frame(model_fid, "targetE", ENUMF_TARGET) {
                    world.set_frame_on(te, false);
                }
                if let Some(tn) = world.find_child_frame(model_fid, "targetN", ENUMF_TARGET) {
                    world.set_frame_on(tn, false);
                }
                self.driver.animation_number = -1;
                self.driver.new_animation_number = RANIM_SALINDRIVER;
                self.driver.set_anim(1, world);
                self.persons.push(self.driver.clone());
            }
        }

        // Seated passengers from a nearby traffic generator (< 1_000_000 m).
        let gen_models: Option<Vec<String>> = world
            .actors
            .values()
            .filter(|a| {
                a.actor_type == ACTOR_TRAFFIC_GENERATOR
                    && (a.pos - self.base.pos).magnitude() < 1_000_000.0
                    && !a.traffic_models.is_empty()
            })
            .next_back()
            .map(|a| a.traffic_models.clone());

        if let Some(models) = gen_models {
            let floor_y = world.vehicle_floor_hit.map_or(0.0, |v| v.y);
            let count = (world.rnd_int(self.num_wagons as i32) + 1) * world.rnd_int(5) + 3;
            for _ in 0..count {
                let idx = world.rnd_int(models.len() as i32) as usize;
                let model_name = &models[idx];
                let Some(mfid) = world.open_or_get_model(model_name) else {
                    continue;
                };
                let excluded = world
                    .find_child_frame(mfid, "back1", ENUMF_ALL)
                    .and_then(|bf| world.frames.get(&bf))
                    .is_some_and(|f| {
                        let b = f.property.as_bytes();
                        b.len() > 3
                            && matches!(b[2].to_ascii_uppercase(), b'B' | b'D' | b'E')
                    });
                if excluded {
                    world.release_frame(mfid);
                    continue;
                }
                let pid = world.alloc_person_id();
                let mut person = RailHuman::new(pid, false);
                person.frame_model = Some(mfid);
                person.should_keep_sitting = world.rnd_int(200) + 5;
                person.wagon_index = world.rnd_int((self.num_wagons + 1) as i32) as u32;
                let seat = self.seats.find_free_seat(person.wagon_index, None, 0.0);
                if seat == RSEAT_NONE {
                    world.release_frame(mfid);
                    continue;
                }
                self.seats.reserve_seat(seat, pid);
                person.seat_index = seat as i32;
                person.should_keep_sitting = world.rnd_int(5) + 3;
                person.state = RH_SITTING;
                let parent_fid = if person.wagon_index > 0 {
                    self.wagon_frames
                        .get((person.wagon_index - 1) as usize)
                        .copied()
                        .flatten()
                } else {
                    self.base.frame
                };
                world.link_frame(mfid, parent_fid);
                let mut sp = self.seats.get_seat_pos(seat);
                let sd = self.seats.get_seat_dir(seat);
                sp.x = if sp.x < 0.0 { -0.5 } else { 0.5 };
                sp.y = floor_y;
                if let Some(mf) = world.frames.get_mut(&mfid) {
                    mf.pos = sp;
                    mf.set_dir(sd, 0.0);
                }
                world.update_frame(mfid);
                if let Some(te) = world.find_child_frame(mfid, "targetE", ENUMF_TARGET) {
                    world.set_frame_on(te, false);
                }
                if let Some(tn) = world.find_child_frame(mfid, "targetN", ENUMF_TARGET) {
                    world.set_frame_on(tn, false);
                }
                person.animation_number = -1;
                person.new_animation_number = if person.is_woman(world) {
                    RANIM_ZEN_SALSEZ + world.rnd_int(2)
                } else {
                    RANIM_SED
                };
                person.set_anim(500, world);
                self.persons.push(person);
            }
        }

        // Semaphore discovery along this track if not yet searched.
        if let Some(&start_idx_u32) = self.back_nodes.first() {
            let start_idx = start_idx_u32 as usize;
            if start_idx < world.web_path.nodes.len()
                && (world.web_path.nodes[start_idx].flags & WEBF_SEMA_SEARCHED) == 0
            {
                let crossing_count = world.roads.crossings.len();
                for ci in 0..crossing_count {
                    let crossing = world.roads.crossings[ci].clone();
                    if !crossing.semaphore {
                        continue;
                    }
                    for &cn in &crossing.conns {
                        if cn == NEARNODE_NONE || self.back_nodes.is_empty() {
                            continue;
                        }
                        let rn_idx = (cn & NEARNODE_INDEX) as usize;
                        let Some(&rn) = world.roads.nodes.get(rn_idx) else {
                            continue;
                        };
                        world.web_path.nodes[start_idx].flags |= WEBF_SEMA_SEARCHED;
                        let mut best_idx = start_idx;
                        let mut best_len =
                            (rn.pos - world.web_path.nodes[start_idx].pos).magnitude();
                        let start_conns = world.web_path.nodes[start_idx].conns.len();
                        let mut cur_opt = world.web_path.nodes[start_idx]
                            .conns
                            .iter()
                            .find(|c| (c.flags & WEBF_ONEWAY) == 0)
                            .map(|c| c.node as usize);
                        let mut steps = 0usize;
                        while let Some(cur) = cur_opt {
                            if cur == start_idx
                                || cur >= world.web_path.nodes.len()
                                || steps >= MAX_WALK_STEPS
                            {
                                break;
                            }
                            steps += 1;
                            world.web_path.nodes[cur].flags |= WEBF_SEMA_SEARCHED;
                            let len = (rn.pos - world.web_path.nodes[cur].pos).magnitude();
                            if best_len > len {
                                best_len = len;
                                best_idx = cur;
                            }
                            let next_opt = world.web_path.nodes[cur]
                                .conns
                                .iter()
                                .take(start_conns)
                                .find(|c| (c.flags & WEBF_ONEWAY) == 0)
                                .map(|c| c.node as usize);
                            if next_opt == Some(cur) {
                                break;
                            }
                            cur_opt = next_opt;
                        }
                        let prev_opt = world.web_path.nodes[best_idx]
                            .conns
                            .iter()
                            .find(|c| (c.flags & WEBF_ONEWAY) != 0)
                            .map(|c| c.node as usize);
                        if let Some(prev_idx) = prev_opt {
                            if prev_idx < world.web_path.nodes.len() {
                                let along = world.web_path.nodes[best_idx].pos
                                    - world.web_path.nodes[prev_idx].pos;
                                let across = crossing.pos - rn.pos;
                                let angle = across.angle_to(along);
                                if best_len < 6.0 && (-0.5..0.5).contains(&angle) {
                                    world.web_path.nodes[best_idx].flags |= WEBF_SEMAPHORE;
                                    world.semaphores.push(RailSemaphore {
                                        crossing_index: ci,
                                        web_node_index: best_idx,
                                    });
                                }
                            }
                        }
                    }
                }
            }
        }

        if let Some(main_f) = self.base.frame.and_then(|fid| world.frames.get(&fid)) {
            self.bound = main_f.hr_bvol;
        }
        world.rlws.push(self.base.actor_id);
        let rain_fid = world.create_frame(FRAME_DUMMY, "rail_rain_dummy");
        world.rain_dummy = Some(rain_fid);
        self.sync_world_snapshot(world);
    }

    /// Faithful port of `C_railway::GameDone` (`game/vehicles/C_railway.cpp:2560`, VA `0x0048cfa0`, RVA `0x8cfa0`).
    ///
    /// Releases sounds, glass, lights, wagons, collisions, passengers, seats, entries, doors,
    /// global railway tables, and `rain_dummy`.
    pub fn game_done(&mut self, world: &mut RailWorld) {
        self.back_nodes.clear();
        self.forward_nodes.clear();
        for (i, sound_slot) in self.sounds.iter_mut().enumerate() {
            if let Some(sid) = sound_slot.take() {
                world.link_frame(sid, None);
                world.set_sound_on(sid, false);
                world.stored_sounds.push((self.base.actor_id, i, sid));
            }
        }
        if let Some(es) = self.extra_sound.take() {
            world.link_frame(es, None);
            world.set_sound_on(es, false);
            world.release_frame(es);
        }
        self.glass.game_done(world);
        for l in &self.lights {
            world.release_frame(l.frame);
        }
        self.lights.clear();

        if let Some(fid) = self.base.frame {
            let light_ids = world.collect_children_by_flags(fid, ENUMF_LIGHT);
            for lid in light_ids {
                if let Some(lf) = world.frames.get_mut(&lid) {
                    cb_enum_destroy(lf);
                }
            }
        }
        for wf_opt in &self.wagon_frames {
            if let Some(wfid) = *wf_opt {
                let light_ids = world.collect_children_by_flags(wfid, ENUMF_LIGHT);
                for lid in light_ids {
                    if let Some(lf) = world.frames.get_mut(&lid) {
                        cb_enum_destroy(lf);
                    }
                }
            }
        }

        self.pos_deltas.clear();
        self.dir_deltas.clear();
        self.wagon_angles.clear();

        for wf_opt in self.wagon_frames.drain(..) {
            if let Some(wfid) = wf_opt {
                if let Some(wf) = world.frames.get_mut(&wfid) {
                    wf.actor_id = None;
                }
                world.link_frame(wfid, None);
                world.stored_models.push(wfid);
            }
        }
        self.wagon_pos.clear();
        self.wagon_dirs.clear();

        self.base.game_done(world);

        for cid in self.colls.drain(..) {
            world.dyn_erase(cid);
            if !self.metro {
                world.radar_remove(cid);
            }
        }
        self.inv_matrices.clear();
        for dcid in self.dummy_colls.drain(..) {
            world.dyn_erase(dcid);
        }
        self.dyn_colls.clear();

        for mut person in self.persons.drain(..) {
            if let Some(mfid) = person.frame_model {
                world.link_frame(mfid, None);
                world.stored_models.push(mfid);
            }
            person.done(world);
        }
        for pcid in self.person_colls.drain(..) {
            world.dyn_erase(pcid);
        }
        world.schedule_table.clear();
        world.rlws.clear();
        self.ahead = None;
        self.seats.destroy();
        self.entries.destroy();
        self.doors.destroy();
        self.inner_entry_objects.clear();
        self.outer_entry_objects.clear();
        world.semaphores.clear();

        if let Some(rain_fid) = world.rain_dummy.take() {
            world.release_frame(rain_fid);
            world.weather_dummies.remove(&rain_fid);
        }
    }

    /// Faithful port of `C_railway::AI` (`game/vehicles/C_railway.cpp:1403`, VA `0x00488140`, RVA `0x88140`).
    ///
    /// Runs distance hysteresis (`CheckDistance`), passenger state machine, door ticking, and
    /// the full `rlw_state` state machine (`RLW_STOPPED`, `RLW_LEAVING`, `RLW_ENTERING`,
    /// `RLW_DOORS_OPEN`, `RLW_SCHEDULE`, `RLW_DEPART`, `RLW_DRIVE`, `RLW_OBSTACLE`,
    /// `RLW_FOLLOW`, `RLW_STOP_SLOW`, `RLW_SIGNAL_SLOW`, `RLW_NO_DRIVER`).
    pub fn ai(&mut self, time: u32, world: &mut RailWorld) {
        if world.salina_v_kine {
            return;
        }
        self.rlw_flags = 0;
        let cam_pos = world.camera_pos;
        self.check_distance(cam_pos);
        let traffic =
            self.visibility == RAILVIS_SHOWN || self.visibility == RAILVIS_TO_SHOW;
        if traffic {
            self.traffic_ai(time, world);
        }
        self.doors.tick(time);

        match self.rlw_state {
            RLW_STOPPED => {
                if let Some(s) = self.sounds[RAILSND_ENGINE] {
                    world.set_sound_on(s, false);
                }
                if let Some(s) = self.sounds[RAILSND_BROUSICKA] {
                    world.set_sound_on(s, false);
                }
                self.sync_player_entries(world);
                for p in &mut self.persons {
                    p.should_keep_sitting -= 1;
                }
                if self.metro {
                    self.play_metro_horn(true, world);
                }
                self.set_rlw_state(RLW_LEAVING, world);
            }
            RLW_LEAVING => {
                self.doors.open();
                if !self.want_leave() {
                    self.set_rlw_state(RLW_ENTERING, world);
                    self.export_entries(world);
                }
            }
            RLW_ENTERING => {
                self.doors.open();
                if !self.want_enter() {
                    self.set_rlw_state(RLW_DOORS_OPEN, world);
                }
            }
            RLW_DOORS_OPEN => {
                self.doors.open();
                if self.state_time > 10000 {
                    self.state_time = 0;
                    self.set_rlw_state(RLW_SCHEDULE, world);
                }
                self.state_time = self.state_time.saturating_add(time);
            }
            RLW_SCHEDULE => {
                let node_opt = self.back_nodes.first().map(|&n| n as usize);
                if self.lock_count == 0 && self.is_on_schedule(node_opt, world) {
                    self.set_rlw_state(RLW_DEPART, world);
                }
            }
            RLW_DEPART => {
                if self.metro {
                    self.play_metro_horn(false, world);
                } else if let Some(horn) = self.sounds[RAILSND_HORN] {
                    if !world.is_sound_playing(horn)
                        && world.construct_sound(horn, self.sound_ids[RAILSND_HORN])
                    {
                        world.set_sound_on(horn, true);
                    }
                }
                self.doors.close();
                self.drive_speed = 0.0;
                self.safe_speed = self.max_speed;
                for v in &mut self.pos_deltas {
                    v.zero();
                }
                for v in &mut self.dir_deltas {
                    v.zero();
                }
                self.remove_inner_entries(world);
                self.remove_outer_entries(world);
                self.state_time = 0;
                self.set_rlw_state(RLW_DRIVE, world);
            }
            RLW_DRIVE => {
                self.state_time = self.state_time.saturating_add(time);
                self.doors.close();
                if let Some(eng) = self.sounds[RAILSND_ENGINE] {
                    if self.max_speed.abs() > MRG_ZERO {
                        world.set_sound_volume(eng, self.drive_speed / self.max_speed);
                    }
                }
                self.place(time, world);
                if traffic {
                    self.collide(world);
                }
                let mut cos_turn = 0.0;
                self.safe_speed = self.get_safe_speed(&mut cos_turn, world);
                self.do_brousicka(world);
                if (self.rlw_flags & RLWF_STOP_POINT) != 0 && traffic {
                    self.drive_speed = 0.0;
                    self.safe_speed = 0.0;
                    self.rlw_state = RLW_STOPPED;
                    self.state_time = 0;
                    return;
                }
                if traffic {
                    let (dist, stop_type) = self.must_stop(world);
                    match stop_type {
                        WEBF_STOP => {
                            if self.state_time > 2000 && dist > 0.0 && self.brake_dist >= dist {
                                self.safe_speed = 0.0;
                                self.set_rlw_state(RLW_STOP_SLOW, world);
                            }
                        }
                        WEBF_SEMAPHORE => {
                            if dist > 0.0 {
                                self.set_rlw_state(RLW_SIGNAL_SLOW, world);
                            }
                        }
                        _ => {}
                    }
                }
                let obstacle = self.preduce_movement(world);
                if traffic && obstacle {
                    self.safe_speed = 0.0;
                    self.set_rlw_state(RLW_OBSTACLE, world);
                    self.state_time = 0;
                    return;
                }
                let accel_step = time as f32 * self.acceleration * 0.001;
                if self.safe_speed > self.drive_speed {
                    self.drive_speed += accel_step;
                    if self.drive_speed > self.safe_speed {
                        self.drive_speed = self.safe_speed;
                    }
                }
                if self.safe_speed < self.drive_speed {
                    self.drive_speed -= accel_step;
                    if self.drive_speed < self.safe_speed {
                        self.drive_speed = self.safe_speed;
                    }
                }
            }
            RLW_OBSTACLE => {
                if !self.metro && self.drive_speed == 0.0 {
                    self.sync_player_entries(world);
                }
                self.doors.close();
                if self.drive_speed > 0.0 {
                    if let Some(eng) = self.sounds[RAILSND_ENGINE] {
                        if self.max_speed.abs() > MRG_ZERO {
                            world.set_sound_volume(eng, self.drive_speed / self.max_speed);
                        }
                    }
                    self.drive_speed -= time as f32 * self.acceleration * 0.001;
                    if self.drive_speed <= 0.0 {
                        self.drive_speed = 0.0;
                        self.state_time = 0;
                    } else if !self.preduce_movement(world) && self.lock_count == 0 {
                        self.remove_inner_entries(world);
                        self.remove_outer_entries(world);
                        self.safe_speed = self.max_speed;
                        self.state_time = 0;
                        self.set_rlw_state(RLW_DRIVE, world);
                    }
                } else {
                    if let Some(eng) = self.sounds[RAILSND_ENGINE] {
                        world.set_sound_on(eng, false);
                    }
                    self.state_time = self.state_time.saturating_add(time);
                    if self.state_time > 5000 && !self.preduce_movement(world) {
                        self.remove_inner_entries(world);
                        self.remove_outer_entries(world);
                        self.safe_speed = self.max_speed;
                        self.state_time = 0;
                        self.set_rlw_state(RLW_DRIVE, world);
                    }
                }
                if !self.metro && self.drive_speed == 0.0 && self.horn_timer.tick(time) {
                    if let Some(horn) = self.sounds[RAILSND_HORN] {
                        if !world.is_sound_playing(horn)
                            && world.construct_sound(horn, self.sound_ids[RAILSND_HORN])
                        {
                            world.set_sound_on(horn, true);
                            self.horn_timer.reset(7000);
                        }
                    }
                }
                self.place(time, world);
                if traffic {
                    self.collide(world);
                }
                if (self.rlw_flags & RLWF_STOP_POINT) != 0 && traffic {
                    self.drive_speed = 0.0;
                    self.safe_speed = 0.0;
                    self.set_rlw_state(RLW_STOPPED, world);
                    self.state_time = 0;
                }
            }
            RLW_FOLLOW => {
                let Some(ahead_id) = self.ahead else {
                    return;
                };
                if ahead_id == self.base.actor_id {
                    return;
                }
                if !self.metro && self.drive_speed == 0.0 {
                    self.sync_player_entries(world);
                }
                let my_pos = self
                    .base
                    .frame
                    .and_then(|fid| world.frames.get(&fid))
                    .map_or(self.base.pos, |f| f.pos);
                let ahead_tail_pos = world
                    .rail_snapshots
                    .get(&ahead_id)
                    .map_or(Vec3::ZERO, |s| s.last_wagon_pos);
                if self.drive_speed > 0.0 {
                    if let Some(eng) = self.sounds[RAILSND_ENGINE] {
                        if self.max_speed.abs() > MRG_ZERO {
                            world.set_sound_volume(eng, self.drive_speed / self.max_speed);
                        }
                    }
                    self.drive_speed -= time as f32 * self.acceleration * 0.001;
                    if self.drive_speed <= 0.0 {
                        self.drive_speed = 0.0;
                        self.state_time = 0;
                    }
                    if (my_pos - ahead_tail_pos).magnitude2() > 100.0 {
                        self.drive_speed = 0.0;
                    }
                } else {
                    if let Some(eng) = self.sounds[RAILSND_ENGINE] {
                        world.set_sound_on(eng, false);
                    }
                    self.state_time = self.state_time.saturating_add(time);
                }
                self.place(time, world);
                if traffic {
                    self.collide(world);
                    if (self.rlw_flags & RLWF_STOP_POINT) != 0 {
                        self.drive_speed = 0.0;
                        self.safe_speed = 0.0;
                        self.set_rlw_state(RLW_STOPPED, world);
                        self.state_time = 0;
                        return;
                    }
                }
                if (my_pos - ahead_tail_pos).magnitude2() > 2500.0 && self.lock_count == 0 {
                    self.remove_inner_entries(world);
                    self.remove_outer_entries(world);
                    self.safe_speed = self.max_speed;
                    self.state_time = 0;
                    self.set_rlw_state(self.saved_rlw_state, world);
                }
            }
            RLW_STOP_SLOW => {
                if let Some(eng) = self.sounds[RAILSND_ENGINE] {
                    if self.max_speed.abs() > MRG_ZERO {
                        world.set_sound_volume(eng, self.drive_speed / self.max_speed);
                    }
                }
                let (dist, stop_type) = self.must_stop(world);
                if dist > 0.0 && stop_type == WEBF_STOP {
                    let speed = self.drive_speed;
                    self.drive_speed = speed - speed * speed / (dist * 2.0) * time as f32 * 0.001;
                    if self.drive_speed <= 0.0 {
                        self.drive_speed = 0.0;
                        self.safe_speed = 0.0;
                        self.state_time = 0;
                        self.set_rlw_state(RLW_STOPPED, world);
                    }
                } else {
                    self.drive_speed = 0.0;
                    self.safe_speed = 0.0;
                    self.state_time = 0;
                    self.set_rlw_state(RLW_STOPPED, world);
                }
                self.place(time, world);
                if traffic {
                    self.collide(world);
                }
                if (self.rlw_flags & RLWF_STOP_POINT) != 0 && traffic {
                    self.drive_speed = 0.0;
                    self.safe_speed = 0.0;
                    self.state_time = 0;
                    self.set_rlw_state(RLW_STOPPED, world);
                }
            }
            RLW_SIGNAL_SLOW => {
                if !self.metro && self.drive_speed == 0.0 {
                    self.sync_player_entries(world);
                }
                if self.drive_speed > 0.0 {
                    if let Some(eng) = self.sounds[RAILSND_ENGINE] {
                        if self.max_speed.abs() > MRG_ZERO {
                            world.set_sound_volume(eng, self.drive_speed / self.max_speed);
                        }
                    }
                    self.drive_speed -= time as f32 * self.acceleration * 0.001;
                    if self.drive_speed <= 0.0 {
                        self.drive_speed = 0.0;
                    }
                } else if let Some(eng) = self.sounds[RAILSND_ENGINE] {
                    world.set_sound_on(eng, false);
                }
                self.place(time, world);
                if traffic {
                    self.collide(world);
                }
                if (self.rlw_flags & RLWF_SEMA_POINT) != 0 {
                    self.drive_speed = 0.0;
                    self.safe_speed = 0.0;
                }
                if let Some(axis_is_x) = self.semaphore_axis_x {
                    let phase = world.semaphore_phase_value(axis_is_x);
                    if (RAIL_SEMAPHORE_COLORS[phase] & SEMAPHORE_GREEN) != 0
                        && self.lock_count == 0
                    {
                        self.remove_inner_entries(world);
                        self.remove_outer_entries(world);
                        self.set_rlw_state(RLW_DRIVE, world);
                    }
                }
            }
            RLW_NO_DRIVER => {
                if let Some(eng) = self.sounds[RAILSND_ENGINE] {
                    world.set_sound_on(eng, false);
                }
                if self.drive_speed == 0.0 {
                    self.sync_player_entries(world);
                }
                self.safe_speed = 0.0;
                if self.drive_speed > 0.0 {
                    if let Some(eng) = self.sounds[RAILSND_ENGINE] {
                        if self.max_speed.abs() > MRG_ZERO {
                            world.set_sound_volume(eng, self.drive_speed / self.max_speed);
                        }
                    }
                    self.drive_speed -= time as f32 * self.acceleration * 0.001;
                    if self.drive_speed <= 0.0 {
                        self.drive_speed = 0.0;
                    }
                } else if let Some(eng) = self.sounds[RAILSND_ENGINE] {
                    world.set_sound_on(eng, false);
                }
            }
            _ => {}
        }
        self.sync_world_snapshot(world);
    }

    /// Faithful port of `C_railway::Update` (`game/vehicles/C_railway.cpp:1886`, VA `0x004894d0`, RVA `0x894d0`).
    ///
    /// Executes visibility activation/deactivation transitions (`RAILVIS_TO_SHOW` / `RAILVIS_TO_HIDE`),
    /// updates sound, frame, collision, door, and projector light transforms, then resolves
    /// following behind any closer railway vehicle (`FindVehicleAhead` + `StopBehindVehicleAhead`).
    pub fn update(&mut self, _time: u32, world: &mut RailWorld) {
        let visible =
            self.visibility == RAILVIS_SHOWN || self.visibility == RAILVIS_TO_SHOW;

        if self.visibility == RAILVIS_TO_SHOW {
            self.in_range_activate(world);
        }

        if self.visibility == RAILVIS_TO_HIDE {
            if let Some(eng) = self.sounds[RAILSND_ENGINE] {
                world.set_sound_on(eng, false);
            }
            if let Some(br) = self.sounds[RAILSND_BROUSICKA] {
                world.set_sound_on(br, false);
            }
            if let Some(fid) = self.base.frame {
                world.set_frame_on(fid, false);
            }
            if let Some(&cid) = self.colls.first() {
                if !self.metro {
                    world.radar_remove(cid);
                }
                world.dyn_erase(cid);
            }
            for w in 0..self.num_wagons {
                if let Some(wfid) = self.wagon_frames.get(w).copied().flatten() {
                    world.set_frame_on(wfid, false);
                }
                if let Some(&cid) = self.colls.get(w + 1) {
                    if !self.metro {
                        world.radar_remove(cid);
                    }
                    world.dyn_erase(cid);
                }
            }
            for l in &self.lights {
                world.set_frame_on(l.frame, false);
            }
            for pcid in self.person_colls.drain(..) {
                world.dyn_erase(pcid);
            }
            let seat_fid = self
                .base
                .frame
                .and_then(|fid| world.find_child_frame(fid, "ridic", ENUMF_DUMMY));
            let seat_pose = seat_fid
                .and_then(|sf| world.frames.get(&sf))
                .map(|f| (f.pos, f.rot));

            let mut i = 0usize;
            while i < self.persons.len() {
                let st = self.persons[i].state;
                if st == RH_SITTING || st == RH_DRIVER || st == RH_DRIVER_DEAD {
                    if st == RH_DRIVER_DEAD {
                        if let (Some((spos, srot)), Some(mfid)) =
                            (seat_pose, self.persons[i].frame_model)
                        {
                            if let Some(mf) = world.frames.get_mut(&mfid) {
                                mf.pos = spos;
                                mf.rot = srot;
                            }
                            world.update_frame(mfid);
                        }
                        self.persons[i].state = RH_DRIVER;
                        self.persons[i].new_animation_number = RANIM_SALINDRIVER;
                    }
                    i += 1;
                } else {
                    let mut person = self.persons.remove(i);
                    if person.seat_index >= 0 {
                        self.seats.empty_seat(person.seat_index as u32, person.id);
                    }
                    if let Some(mfid) = person.frame_model {
                        world.release_frame(mfid);
                    }
                    person.done(world);
                }
            }
            if self.rlw_state == RLW_NO_DRIVER {
                self.rlw_state = self.saved_rlw_state;
                self.remove_inner_entries(world);
                self.remove_outer_entries(world);
            }
            self.lock_count = 0;
        }

        if visible {
            for s_opt in &self.sounds {
                if let Some(sid) = *s_opt {
                    if world.is_sound_playing(sid) {
                        world.update_frame(sid);
                    }
                }
            }
            if let Some(es) = self.extra_sound {
                world.update_frame(es);
            }
            if let Some(fid) = self.base.frame {
                if let Some(f) = world.frames.get_mut(&fid) {
                    f.pos = self.base.pos;
                    f.set_dir(self.base.dir, 0.0);
                }
                world.set_frame_sector(fid);
                world.update_frame(fid);
            }

            if let Some(&main_cid) = self.colls.first() {
                if let Some(cfid) = self.coll_frame {
                    if let Some(cf) = world.frames.get(&cfid) {
                        let wp = cf.world_pos();
                        let ws = cf.world_scale;
                        let mut cm = cf.world_matrix;
                        if ws.x.abs() > MRG_ZERO {
                            cm.set_row(0, cm.row(0) * (1.0 / ws.x));
                        }
                        if ws.y.abs() > MRG_ZERO {
                            cm.set_row(1, cm.row(1) * (1.0 / ws.y));
                        }
                        if ws.z.abs() > MRG_ZERO {
                            cm.set_row(2, cm.row(2) * (1.0 / ws.z));
                        }
                        self.coll_matrix = cm;
                        let inv = cm.inverted();
                        if !self.inv_matrices.is_empty() {
                            self.inv_matrices[0] = inv;
                        }
                        world.dyn_update(main_cid, wp, Some(cm), Some(inv));
                    }
                } else if let Some(main_f) =
                    self.base.frame.and_then(|fid| world.frames.get(&fid))
                {
                    let wm = main_f.world_matrix;
                    let inv = wm.inverted();
                    if !self.inv_matrices.is_empty() {
                        self.inv_matrices[0] = inv;
                    }
                    let bpos = main_f.hr_bvol.bsphere.pos.mul_mat4(&wm);
                    world.dyn_update(main_cid, bpos, Some(wm), Some(inv));
                }
            }

            for p in &self.persons {
                let Some(pfid) = p.frame_model else {
                    continue;
                };
                for &pcid in &self.person_colls {
                    let match_frm = world.colls.get(&pcid).and_then(|c| c.frame) == Some(pfid);
                    if match_frm {
                        if let Some(pf) = world.frames.get(&pfid) {
                            let bpos = pf.hr_bvol.bsphere.pos.mul_mat4(&pf.world_matrix);
                            world.dyn_update(pcid, bpos, None, None);
                        }
                        break;
                    }
                }
            }

            for w in 0..self.num_wagons {
                if let Some(wfid) = self.wagon_frames.get(w).copied().flatten() {
                    let wpos = self.wagon_pos.get(w).copied().unwrap_or(Vec3::ZERO);
                    let wdir = self.wagon_dirs.get(w).copied().unwrap_or(Vec3::UNIT_Z);
                    if let Some(wf) = world.frames.get_mut(&wfid) {
                        wf.pos = wpos;
                        wf.set_dir(wdir, 0.0);
                    }
                    world.set_frame_sector(wfid);
                    world.update_frame(wfid);
                    if let Some(wf) = world.frames.get(&wfid) {
                        let wm = wf.world_matrix;
                        let inv = wm.inverted();
                        if let Some(slot) = self.inv_matrices.get_mut(w + 1) {
                            *slot = inv;
                        }
                        let bpos = wf.hr_bvol.bsphere.pos.mul_mat4(&wm);
                        if let Some(&cid) = self.colls.get(w + 1) {
                            world.dyn_update(cid, bpos, Some(wm), Some(inv));
                        }
                    }
                }
            }

            self.doors.place(world);

            for l in &self.lights {
                let parent_mat = world
                    .frames
                    .get(&l.parent)
                    .map_or(Mat4::IDENTITY, |f| f.world_matrix);
                let lpos = l.pos.mul_mat4(&parent_mat);
                let lrot = l.rot.rotate_by_matrix(&parent_mat);
                if let Some(lf) = world.frames.get_mut(&l.frame) {
                    lf.pos = lpos;
                    lf.rot = lrot;
                }
                world.update_frame(l.frame);
            }
        } else {
            if let Some(fid) = self.base.frame {
                if let Some(f) = world.frames.get_mut(&fid) {
                    f.pos = self.base.pos;
                    f.set_dir(self.base.dir, 0.0);
                }
                world.set_frame_sector(fid);
                world.update_frame(fid);
            }
            for w in 0..self.num_wagons {
                if let Some(wfid) = self.wagon_frames.get(w).copied().flatten() {
                    let wpos = self.wagon_pos.get(w).copied().unwrap_or(Vec3::ZERO);
                    let wdir = self.wagon_dirs.get(w).copied().unwrap_or(Vec3::UNIT_Z);
                    if let Some(wf) = world.frames.get_mut(&wfid) {
                        wf.pos = wpos;
                        wf.set_dir(wdir, 0.0);
                    }
                    world.set_frame_sector(wfid);
                    world.update_frame(wfid);
                }
            }
        }

        self.sync_world_snapshot(world);
        if self.ahead.is_none() {
            self.find_vehicle_ahead(world);
        }
        self.stop_behind_vehicle_ahead(world);
    }

    // ---- Internal railway helpers supporting the 15 ported functions ----

    pub fn lock(&mut self) {
        self.lock_count = self.lock_count.saturating_add(1);
    }

    pub fn unlock(&mut self) {
        if self.lock_count > 0 {
            self.lock_count -= 1;
        }
    }

    fn set_rlw_state(&mut self, state: u32, world: &mut RailWorld) {
        if state == RLW_DRIVE {
            if let Some(eng) = self.sounds[RAILSND_ENGINE] {
                world.set_sound_on(eng, true);
            }
        }
        self.rlw_state = state;
    }

    fn check_distance(&mut self, cam_pos: Vec3) {
        if (cam_pos - self.front_pos).magnitude2() >= 250_000.0 {
            self.visibility = match self.visibility {
                RAILVIS_SHOWN | RAILVIS_TO_SHOW => RAILVIS_TO_HIDE,
                RAILVIS_TO_HIDE => RAILVIS_HIDDEN,
                other => other,
            };
        } else {
            self.visibility = match self.visibility {
                RAILVIS_TO_HIDE | RAILVIS_HIDDEN => RAILVIS_TO_SHOW,
                RAILVIS_TO_SHOW => RAILVIS_SHOWN,
                other => other,
            };
        }
    }

    fn in_range_activate(&self, world: &mut RailWorld) {
        if self.rlw_state == RLW_DRIVE {
            if let Some(eng) = self.sounds[RAILSND_ENGINE] {
                world.set_sound_on(eng, true);
            }
        }
        if let Some(fid) = self.base.frame {
            world.set_frame_on(fid, true);
        }
        if let Some(&cid) = self.colls.first() {
            if !self.metro {
                world.radar_add(cid, RAILWAY_RADAR_COLOR);
            }
            world.dyn_reinsert(cid);
        }
        for w in 0..self.num_wagons {
            if let Some(wfid) = self.wagon_frames.get(w).copied().flatten() {
                world.set_frame_on(wfid, true);
            }
            if let Some(&cid) = self.colls.get(w + 1) {
                if !self.metro {
                    world.radar_add(cid, RAILWAY_RADAR_COLOR);
                }
                world.dyn_reinsert(cid);
            }
        }
        for l in &self.lights {
            world.set_frame_on(l.frame, true);
        }
    }

    fn sync_player_entries(&self, world: &mut RailWorld) {
        let Some(pid) = world.player_actor else {
            return;
        };
        let riding = world
            .actors
            .get(&pid)
            .is_some_and(|p| p.car_actor == Some(self.base.actor_id));
        if riding {
            self.add_inner_entries(world);
        } else {
            self.add_outer_entries(world);
        }
    }

    fn add_inner_entries(&self, world: &mut RailWorld) {
        for e in &self.inner_entry_objects {
            world.add_using_object(e.clone());
        }
    }

    fn add_outer_entries(&self, world: &mut RailWorld) {
        for e in &self.outer_entry_objects {
            world.add_using_object(e.clone());
        }
    }

    fn remove_inner_entries(&self, world: &mut RailWorld) {
        for e in &self.inner_entry_objects {
            world.del_using_object(e.actor_id, e.tag);
        }
    }

    fn remove_outer_entries(&self, world: &mut RailWorld) {
        for e in &self.outer_entry_objects {
            world.del_using_object(e.actor_id, e.tag);
        }
    }

    fn gen_entries(&mut self) {
        self.inner_entry_objects.clear();
        self.outer_entry_objects.clear();
        let n = self.entries.entries.len();
        for (i, ent) in self.entries.entries.iter().enumerate() {
            let mut op = ent.outer_pos;
            op.y += 1.0;
            self.outer_entry_objects.push(UsingObjectEntry {
                actor_id: self.base.actor_id,
                tag: i as u32,
                pos: op,
                radius_sq: 0.8,
                matrix_frame: self.base.frame,
                flags: 0,
                frame: None,
                item_id: GAMEITEM_SPECIAL_ACTION,
                action_id: if self.metro {
                    USING_ACTION_BOARD_TRAIN
                } else {
                    USING_ACTION_BOARD_TROLLEY
                },
            });
            let mut ip = ent.inner_pos;
            ip.y += 1.0;
            self.inner_entry_objects.push(UsingObjectEntry {
                actor_id: self.base.actor_id,
                tag: 0x1_0000 + i as u32,
                pos: ip,
                radius_sq: 0.8,
                matrix_frame: self.base.frame,
                flags: 0,
                frame: None,
                item_id: GAMEITEM_SPECIAL_ACTION,
                action_id: if self.metro {
                    USING_ACTION_EXIT_TRAIN
                } else {
                    USING_ACTION_EXIT_TROLLEY
                },
            });
        }
        for w in 0..self.num_wagons {
            let wf = self.wagon_frames.get(w).copied().flatten();
            for (i, ent) in self.entries.entries.iter().enumerate() {
                let slot = ((w + 1) * n + i) as u32;
                let mut op = ent.outer_pos;
                op.y += 1.0;
                self.outer_entry_objects.push(UsingObjectEntry {
                    actor_id: self.base.actor_id,
                    tag: slot,
                    pos: op,
                    radius_sq: 0.8,
                    matrix_frame: wf,
                    flags: 0,
                    frame: None,
                    item_id: GAMEITEM_SPECIAL_ACTION,
                    action_id: USING_ACTION_BOARD_TRAIN,
                });
                let mut ip = ent.inner_pos;
                ip.y += 1.0;
                self.inner_entry_objects.push(UsingObjectEntry {
                    actor_id: self.base.actor_id,
                    tag: 0x1_0000 + slot,
                    pos: ip,
                    radius_sq: 0.8,
                    matrix_frame: wf,
                    flags: 0,
                    frame: None,
                    item_id: GAMEITEM_SPECIAL_ACTION,
                    action_id: USING_ACTION_EXIT_TRAIN,
                });
            }
        }
    }

    fn export_entries(&self, world: &mut RailWorld) {
        let mut emit_for = |wagon: u32, fid_opt: Option<FrameId>| {
            let m = fid_opt
                .and_then(|fid| world.frames.get(&fid))
                .map_or(Mat4::IDENTITY, |f| f.world_matrix);
            for (i, ent) in self.entries.entries.iter().enumerate() {
                let mut d = ent.inner_pos - ent.outer_pos;
                d.y = 0.0;
                if d.x < 0.0 {
                    d.normalize();
                    world.exported_station_entries.push(StationEntry {
                        wagon,
                        entry: i as u32,
                        pos: ent.outer_pos.mul_mat4(&m),
                        dir: d.rotate_by_mat4(&m),
                    });
                }
            }
        };
        emit_for(0, self.base.frame);
        for w in 0..self.num_wagons {
            emit_for((w + 1) as u32, self.wagon_frames.get(w).copied().flatten());
        }
    }

    fn want_leave(&self) -> bool {
        if self.visibility != RAILVIS_SHOWN && self.visibility != RAILVIS_TO_SHOW {
            return false;
        }
        self.persons
            .iter()
            .any(|p| p.state != RH_DYING && p.state != RH_DEAD && p.should_keep_sitting == 0)
    }

    fn want_enter(&self) -> bool {
        if self.visibility != RAILVIS_SHOWN && self.visibility != RAILVIS_TO_SHOW {
            return false;
        }
        self.persons
            .iter()
            .any(|p| (p.state as u32) < (RH_FIND_SEAT as u32))
    }

    fn is_on_schedule(&self, node_opt: Option<usize>, world: &mut RailWorld) -> bool {
        let Some(node_idx) = node_opt else {
            return true;
        };
        let now = world.current_time_ms;
        for item in &mut world.schedule_table {
            if item.web_node_index == node_idx {
                if now.wrapping_sub(item.time_ms) > 60_000 {
                    item.time_ms = now;
                    return true;
                }
                return false;
            }
        }
        world.schedule_table.push(ScheduleItem {
            web_node_index: node_idx,
            time_ms: now,
        });
        true
    }

    fn play_metro_horn(&self, clear_loop: bool, world: &mut RailWorld) {
        let Some(horn) = self.sounds[RAILSND_HORN] else {
            return;
        };
        if world.is_sound_playing(horn) {
            return;
        }
        let mut index: i32 = -1;
        if let Some(pid) = world.player_actor {
            if let Some(pp) = world.actors.get(&pid).map(|a| a.pos) {
                let main_pos = self
                    .base
                    .frame
                    .and_then(|fid| world.frames.get(&fid))
                    .map_or(self.base.pos, |f| f.pos);
                let dist = (main_pos - pp).magnitude();
                for wi in 0..self.num_wagons {
                    if let Some(wp) = self
                        .wagon_frames
                        .get(wi)
                        .copied()
                        .flatten()
                        .and_then(|fid| world.frames.get(&fid))
                        .map(|f| f.pos)
                    {
                        if (wp - pp).magnitude() < dist {
                            index = wi as i32;
                        }
                    }
                }
            }
        }
        if world.construct_sound(horn, self.sound_ids[RAILSND_HORN]) {
            let target = if index == -1 {
                self.base.frame
            } else {
                self.wagon_frames.get(index as usize).copied().flatten()
            };
            world.link_frame(horn, target);
        }
        if clear_loop {
            if let Some(s) = world.frames.get_mut(&horn).and_then(|f| f.sound.as_mut()) {
                s.looping = false;
            }
        }
        world.set_sound_on(horn, true);
    }

    fn traffic_ai(&mut self, time: u32, world: &mut RailWorld) {
        for i in 0..self.persons.len() {
            match self.persons[i].state {
                RH_SITTING => {
                    if self.persons[i].should_keep_sitting == 0 {
                        let seat = self.persons[i].seat_index;
                        let pid = self.persons[i].id;
                        if seat >= 0 {
                            self.seats.empty_seat(seat as u32, pid);
                        }
                        self.persons[i].state = RH_STAND_UP;
                        self.lock();
                    }
                }
                RH_SCARED_SITTING => {
                    if self.persons[i].fear.tick(time) {
                        self.persons[i].state = RH_SITTING;
                        self.persons[i].new_animation_number = if self.persons[i].is_woman(world) {
                            world.rnd_int(2) + RANIM_ZEN_SALSEZ
                        } else {
                            RANIM_SED
                        };
                    }
                }
                RH_PANIC => {
                    if self.persons[i].fear.tick(time) {
                        self.persons[i].state = self.persons[i].old_state;
                        self.persons[i].new_animation_number =
                            self.persons[i].old_animation_number;
                    }
                }
                RH_DYING => {
                    self.persons[i].state = if self.persons[i].is_driver {
                        RH_DRIVER_DEAD
                    } else {
                        RH_DEAD
                    };
                }
                _ => {}
            }
            self.persons[i].set_anim(time, world);
        }
    }

    fn do_panic(&mut self, time: u32, wagon: u32, world: &mut RailWorld) {
        for p in &mut self.persons {
            if !p.is_driver && p.wagon_index == wagon {
                let r = world.rnd_f32() * 0.2 + 0.8;
                p.do_panic((f64::from(r) * f64::from(time)) as u32, world);
            }
        }
    }

    fn create_back_vector(&mut self, pos: Vec3, world: &RailWorld) {
        if self.back_nodes.is_empty() {
            return;
        }
        let mut count = 0u32;
        while self.back_nodes.len() < WAGON_MAX_NODES {
            let Some(&last_u32) = self.back_nodes.last() else {
                break;
            };
            let Some(node) = world.web_path.nodes.get(last_u32 as usize) else {
                break;
            };
            let mut pushed = false;
            for c in node.conns.iter().rev() {
                if (c.flags & WEBF_ONEWAY) != 0 {
                    self.back_nodes.push(u32::from(c.node));
                    pushed = true;
                    break;
                }
            }
            if !pushed {
                break;
            }
            let Some(&new_last) = self.back_nodes.last() else {
                break;
            };
            let dist = world
                .web_path
                .nodes
                .get(new_last as usize)
                .map_or(0.0, |n| (n.pos - pos).magnitude());
            if dist > self.back_dist {
                count += 1;
            }
            if count > 2 {
                break;
            }
        }
    }

    fn create_forward_vector(&mut self, index: u32, dist: f32, world: &RailWorld) {
        let mut total = 0.0_f32;
        let n = self.forward_nodes.len();
        if n > 0 {
            if let Some(mut prev) = world
                .web_path
                .nodes
                .get(self.forward_nodes[0] as usize)
                .map(|nd| nd.pos)
            {
                for &idx in self.forward_nodes.iter().skip(1) {
                    if let Some(cur) = world.web_path.nodes.get(idx as usize).map(|nd| nd.pos) {
                        total += (prev - cur).magnitude();
                        prev = cur;
                    }
                }
            }
        }
        if total > dist {
            return;
        }
        let mut cur_idx = if n > 0 {
            self.forward_nodes[n - 1] as usize
        } else {
            index as usize
        };
        while self.forward_nodes.len() < WAGON_MAX_NODES && total <= dist {
            let Some(node) = world.web_path.nodes.get(cur_idx) else {
                break;
            };
            let prev = node.pos;
            let mut found = None;
            for c in node.conns.iter().rev() {
                if (c.flags & WEBF_ONEWAY) == 0 {
                    found = Some(c.node as usize);
                    break;
                }
            }
            let Some(next_idx) = found else {
                break;
            };
            self.forward_nodes.push(next_idx as u32);
            cur_idx = next_idx;
            if let Some(next_node) = world.web_path.nodes.get(cur_idx) {
                total += (prev - next_node.pos).magnitude();
            } else {
                break;
            }
        }
    }

    fn is_sema_point(&mut self, index: usize, world: &RailWorld) -> bool {
        let Some(node) = world.web_path.nodes.get(index) else {
            return false;
        };
        if (node.flags & WEBF_SEMAPHORE) == 0 {
            return false;
        }
        for s in &world.semaphores {
            if s.web_node_index != index {
                continue;
            }
            let fdir = self
                .base
                .frame
                .and_then(|fid| world.frames.get(&fid))
                .map_or(self.base.dir, SimFrame::get_dir);
            let axis_is_x = fdir.z.abs() < fdir.x.abs();
            self.semaphore_axis_x = Some(axis_is_x);
            let phase = world.semaphore_phase_value(axis_is_x);
            if (RAIL_SEMAPHORE_COLORS[phase] & SEMAPHORE_RED) != 0 {
                return true;
            }
        }
        false
    }

    fn must_stop(&mut self, world: &RailWorld) -> (f32, u16) {
        let Some(&first) = self.back_nodes.first() else {
            return (-1.0, 0);
        };
        let Some(node0) = world.web_path.nodes.get(first as usize) else {
            return (-1.0, 0);
        };
        let mut dist = (self.front_pos - node0.pos).magnitude();
        let mut prev = node0.pos;
        if world.web_path.is_stop_point(first as usize) {
            return (dist, WEBF_STOP);
        }
        if self.is_sema_point(first as usize, world) {
            return (dist, WEBF_SEMAPHORE);
        }
        for &fn_idx in &self.forward_nodes {
            if let Some(nd) = world.web_path.nodes.get(fn_idx as usize) {
                dist += (prev - nd.pos).magnitude();
                if world.web_path.is_stop_point(fn_idx as usize) {
                    return (dist, 0);
                }
                prev = nd.pos;
            }
        }
        (-1.0, 0)
    }

    fn find_back_pos(&self, pos: Vec3, dist: f32, index: &mut usize, world: &RailWorld) -> Vec3 {
        let size = self.back_nodes.len();
        if size == 0 {
            return pos;
        }
        let mut i = (*index).min(size - 1);
        let mut d = Vec3::ZERO;
        while i < size {
            let npos = world
                .web_path
                .nodes
                .get(self.back_nodes[i] as usize)
                .map_or(pos, |n| n.pos);
            d = npos - pos;
            if d.magnitude() > dist + 0.001 {
                break;
            }
            i += 1;
        }
        if i >= size {
            i = size - 1;
        }
        if i == *index {
            d.normalize();
            pos + d * dist
        } else {
            let p_prev = world
                .web_path
                .nodes
                .get(self.back_nodes[i - 1] as usize)
                .map_or(pos, |n| n.pos);
            let p_cur = world
                .web_path
                .nodes
                .get(self.back_nodes[i] as usize)
                .map_or(pos, |n| n.pos);
            let len_a = (p_prev - pos).magnitude();
            let len_b = (p_cur - pos).magnitude();
            let delta = len_b - len_a;
            if delta < MRG_ZERO {
                p_cur
            } else {
                let t = (dist - len_a) / delta;
                *index = i;
                p_prev + (p_cur - p_prev) * t
            }
        }
    }

    fn spring_process(
        &mut self,
        time: u32,
        index: usize,
        front: Vec3,
        back: Vec3,
        world: &RailWorld,
    ) -> Option<(Vec3, Vec3)> {
        if self.drive_speed < MRG_ZERO || self.max_speed.abs() < MRG_ZERO {
            return None;
        }
        let fid_opt = if index == 0 {
            self.base.frame
        } else {
            self.wagon_frames.get(index - 1).copied().flatten()
        };
        let m = fid_opt
            .and_then(|fid| world.frames.get(&fid))
            .map_or(Mat4::IDENTITY, |f| f.world_matrix);
        let k = self.drive_speed / self.max_speed;
        if let Some(ang) = self.wagon_angles.get_mut(index) {
            *ang += (time as f32) / (1000.0 / (12.0 * k));
            if *ang > TAU {
                *ang -= TAU;
            }
            let v = Vec3::UNIT_X.rotate_by_mat4(&m);
            let s = (*ang + FRAC_PI_2).sin();
            let f2 = front + v * (s * 0.03 * k);
            let b2 = back - v * (s * 0.03 * k);
            let mut dir = f2 - b2;
            let out = b2 + dir * 0.5;
            dir.normalize();
            Some((out, dir))
        } else {
            None
        }
    }

    fn place(&mut self, time: u32, world: &RailWorld) {
        self.rlw_flags = 0;
        self.brake_dist = if self.acceleration.abs() > MRG_ZERO {
            self.drive_speed * self.drive_speed / (2.0 * self.acceleration)
        } else {
            0.0
        };
        let Some(&first_u32) = self.back_nodes.first() else {
            return;
        };
        let Some(first_pos) = world
            .web_path
            .nodes
            .get(first_u32 as usize)
            .map(|n| n.pos)
        else {
            return;
        };
        let mut d = first_pos - self.front_pos;
        if self.node_dir.is_null() {
            self.node_dir = d;
        }
        if d.angle_to(self.node_dir) >= FRAC_PI_2 || d.magnitude() < 0.1 {
            self.rlw_flags |= RLWF_NODE;
            if world.web_path.is_stop_point(first_u32 as usize) {
                self.rlw_flags |= RLWF_STOP_POINT;
            }
            if self.is_sema_point(first_u32 as usize, world) {
                self.rlw_flags |= RLWF_SEMA_POINT;
            }
            if !self.forward_nodes.is_empty() {
                let nxt = self.forward_nodes.remove(0);
                self.back_nodes.insert(0, nxt);
            } else if let Some(node) = world.web_path.nodes.get(first_u32 as usize) {
                for c in node.conns.iter().rev() {
                    if (c.flags & WEBF_ONEWAY) == 0 {
                        self.back_nodes.insert(0, u32::from(c.node));
                        break;
                    }
                }
            }
            while self.back_nodes.len() > 2 {
                if let Some(&last_u32) = self.back_nodes.last() {
                    let bpos = world
                        .web_path
                        .nodes
                        .get(last_u32 as usize)
                        .map_or(self.front_pos, |n| n.pos);
                    if self.back_dist < (self.front_pos - bpos).magnitude() {
                        self.back_nodes.pop();
                        continue;
                    }
                }
                break;
            }
            if let Some(np) = world
                .web_path
                .nodes
                .get(self.back_nodes[0] as usize)
                .map(|n| n.pos)
            {
                d = np - self.front_pos;
                self.node_dir = d;
            }
        }
        let first = self.back_nodes[0];
        self.create_forward_vector(first, self.brake_dist + 5.0, world);
        self.back_nodes.clear();
        self.back_nodes.push(first);
        self.create_back_vector(self.front_pos, world);
        d.normalize();
        let step = time as f32 * self.drive_speed * 0.001;
        self.front_pos += d * step;

        let mut index = 1usize;
        self.back_pos = self.find_back_pos(self.front_pos, self.vehicle_length, &mut index, world);
        let old_pos = self.base.pos;
        let old_dir = self.base.dir;
        if let Some((npos, ndir)) =
            self.spring_process(time, 0, self.front_pos, self.back_pos, world)
        {
            self.base.pos = npos;
            self.base.dir = ndir;
        }
        if !self.pos_deltas.is_empty() {
            self.pos_deltas[0] = self.base.pos - old_pos;
            self.dir_deltas[0] = self.base.dir - old_dir;
        }
        let mut back = self.back_pos;
        for i in 0..self.num_wagons {
            let a = self.find_back_pos(
                back,
                (self.wagon_length - self.vehicle_length) * 0.5,
                &mut index,
                world,
            );
            let b = self.find_back_pos(a, self.vehicle_length, &mut index, world);
            let prev_wp = self.wagon_pos.get(i).copied().unwrap_or(Vec3::ZERO);
            let prev_wd = self.wagon_dirs.get(i).copied().unwrap_or(Vec3::UNIT_Z);
            if let Some((npos, ndir)) = self.spring_process(time, i + 1, a, b, world) {
                if let Some(slot) = self.wagon_pos.get_mut(i) {
                    *slot = npos;
                }
                if let Some(slot) = self.wagon_dirs.get_mut(i) {
                    *slot = ndir;
                }
            }
            if let Some(slot) = self.pos_deltas.get_mut(i + 1) {
                *slot = self.wagon_pos.get(i).copied().unwrap_or(Vec3::ZERO) - prev_wp;
            }
            if let Some(slot) = self.dir_deltas.get_mut(i + 1) {
                *slot = self.wagon_dirs.get(i).copied().unwrap_or(Vec3::UNIT_Z) - prev_wd;
            }
            back = b;
        }
    }

    fn collide(&mut self, world: &mut RailWorld) {
        let from_pos = self
            .base
            .frame
            .and_then(|fid| world.frames.get(&fid))
            .map_or(self.base.pos, |f| f.pos);
        if let Some(fid) = self.base.frame {
            if let Some(f) = world.frames.get_mut(&fid) {
                f.pos = self.base.pos;
                f.set_dir(self.base.dir, 0.0);
            }
            world.set_frame_sector(fid);
            world.update_frame(fid);
        }
        let mv = self.base.pos - from_pos;
        let len = mv.magnitude();
        if len <= 0.0001 {
            return;
        }
        let ndir = mv * (1.0 / len);
        let Some(hit) = world.sphere_sweep_hit else {
            return;
        };
        if (hit.flags & COLLHF_DYNAMIC) == 0 {
            return;
        }
        let Some(owner_id) = hit.owner_actor else {
            return;
        };
        let hitpos = hit.hit_pos + hit.normal * -1.5;
        let mut normal = hit.normal;
        let owner_type = world.actors.get(&owner_id).map_or(0, |a| a.actor_type);
        match owner_type {
            ACTOR_CAR => {
                normal.y = 0.0;
                normal.normalize();
                self.move_velocity = ndir * self.drive_speed;
                if let Some(car) = world.actors.get_mut(&owner_id) {
                    car.car_static_impulses.push(RecordedCarImpulse {
                        hit_pos: hitpos,
                        normal,
                        vel: self.move_velocity,
                    });
                }
                self.collided = true;
            }
            ACTOR_DYN_OBJECT => {
                normal.y = 0.0;
                normal.normalize();
                let (o1, o2, mass, m) = world.actors.get(&owner_id).map_or(
                    (Vec3::ZERO, Vec3::ZERO, 100.0, Mat4::IDENTITY),
                    |a| (a.dyn_rvel_o1, a.dyn_rvel_o2, a.dyn_mass, a.dyn_inv_inertia_mat),
                );
                self.move_velocity = ndir * self.drive_speed;
                let r = hitpos - self.base.pos;
                let rel = (self.move_velocity - o2).dot(normal);
                let c = r.cross(normal) * self.inv_inertia;
                let a = c.cross(r);
                let t = o1.cross(normal);
                let u = t.mul_mat4(&m).cross(o1);
                let inv_m = 1.0 / self.vehicle_mass;
                let mut den = (u + a).dot(normal) + 1.0 / mass + inv_m;
                if den.abs() < 1.0e-5 {
                    den = 1.0e-5;
                }
                let j = rel / den;
                let v = normal * j;
                let result = v + (v * inv_m) * mass;
                if let Some(dyn_act) = world.actors.get_mut(&owner_id) {
                    dyn_act.received_collisions.push(RecordedActorCollision {
                        caller: self.base.actor_id,
                        hit_pos: hitpos,
                        vel: result,
                        normal,
                        mass: self.vehicle_mass,
                        frame: None,
                    });
                }
            }
            ACTOR_PLAYER | ACTOR_HUMAN | ACTOR_ENTITY => {
                self.move_velocity = ndir * self.drive_speed;
                let mut v = self.move_velocity;
                v.x *= RAILWAY_PED_VELOCITY_SCALE;
                v.y = 0.0;
                v.z *= RAILWAY_PED_VELOCITY_SCALE;
                if let Some(act) = world.actors.get_mut(&owner_id) {
                    act.received_collisions.push(RecordedActorCollision {
                        caller: self.base.actor_id,
                        hit_pos: hitpos,
                        vel: v,
                        normal,
                        mass: 1.0,
                        frame: None,
                    });
                }
                self.collided = true;
            }
            ACTOR_DON_OCAS => {
                self.move_velocity = ndir * self.drive_speed;
                let mut v = self.move_velocity;
                v.y = 0.0;
                v *= RAILWAY_PED_VELOCITY_SCALE;
                if let Some(act) = world.actors.get_mut(&owner_id) {
                    act.received_collisions.push(RecordedActorCollision {
                        caller: self.base.actor_id,
                        hit_pos: hitpos,
                        vel: v,
                        normal,
                        mass: 1.0,
                        frame: hit.frame,
                    });
                }
                self.collided = true;
            }
            _ => {}
        }
    }

    fn get_safe_speed(&self, cos_turn: &mut f32, world: &RailWorld) -> f32 {
        let Some(&b0) = self.back_nodes.first() else {
            return self.max_speed;
        };
        let Some(mut p) = world.web_path.nodes.get(b0 as usize).map(|n| n.pos) else {
            return self.max_speed;
        };
        let mut pos = self.front_pos;
        let limit = self.brake_dist + 4.0;
        let mut d = p - pos;
        let mut dist = d.magnitude();
        let mut len = dist;
        let mut n = 0usize;
        while dist < limit && n < self.forward_nodes.len() {
            pos = p;
            let Some(np) = world
                .web_path
                .nodes
                .get(self.forward_nodes[n] as usize)
                .map(|nd| nd.pos)
            else {
                break;
            };
            n += 1;
            p = Vec3::new(np.x, np.y + 0.5, np.z);
            d = p - pos;
            len = d.magnitude();
            dist += len;
        }
        let extra = if len > MRG_ZERO {
            d * ((limit - dist + len) / len)
        } else {
            d
        };
        let p_b0 = world.web_path.nodes[b0 as usize].pos;
        let finalize = |mut acc: f32| -> f32 {
            if f64::from(acc) > 0.9865 {
                acc = self.max_speed;
            } else {
                acc *= if self.metro { 15.0 } else { 10.0 };
            }
            if acc < 5.0 {
                5.0
            } else {
                acc
            }
        };
        match n {
            0 => self.max_speed,
            1 => {
                let a = (p_b0 - self.front_pos).normalized();
                let b = extra.normalized();
                finalize(a.dot(b))
            }
            2 => {
                let p_f0 = world.web_path.nodes[self.forward_nodes[0] as usize].pos;
                let a = (p_b0 - self.front_pos).normalized();
                let b = (p_f0 - p_b0).normalized();
                let f = a.dot(b);
                let a2 = extra.normalized();
                *cos_turn = a2.dot(b);
                finalize(*cos_turn * f)
            }
            _ => {
                let p_f0 = world.web_path.nodes[self.forward_nodes[0] as usize].pos;
                let p_f1 = world.web_path.nodes[self.forward_nodes[1] as usize].pos;
                let a = (p_b0 - self.front_pos).normalized();
                let b = (p_f0 - p_b0).normalized();
                let f = a.dot(b);
                let a2 = (p_f1 - p_f0).normalized();
                *cos_turn = a2.dot(b);
                let mut acc = *cos_turn * f;
                for i in 0..(n - 2) {
                    if i + 2 >= self.forward_nodes.len() {
                        break;
                    }
                    let pi = world.web_path.nodes[self.forward_nodes[i] as usize].pos;
                    let pi1 = world.web_path.nodes[self.forward_nodes[i + 1] as usize].pos;
                    let pi2 = world.web_path.nodes[self.forward_nodes[i + 2] as usize].pos;
                    let va = (pi1 - pi).normalized();
                    let vb = (pi2 - pi1).normalized();
                    *cos_turn = va.dot(vb);
                    acc *= *cos_turn;
                }
                finalize(acc)
            }
        }
    }

    fn do_brousicka(&self, world: &mut RailWorld) {
        if self.back_nodes.len() <= 1 || self.forward_nodes.is_empty() {
            return;
        }
        let Some(a) = world
            .web_path
            .nodes
            .get(self.back_nodes[0] as usize)
            .map(|n| n.pos)
        else {
            return;
        };
        let fpos = self
            .base
            .frame
            .and_then(|fid| world.frames.get(&fid))
            .map_or(self.base.pos, |f| f.pos);
        if (fpos - a).magnitude2() >= 25.0 {
            return;
        }
        let (Some(b), Some(f)) = (
            world
                .web_path
                .nodes
                .get(self.back_nodes[1] as usize)
                .map(|n| n.pos),
            world
                .web_path
                .nodes
                .get(self.forward_nodes[0] as usize)
                .map(|n| n.pos),
        ) else {
            return;
        };
        let angle = (a - b).angle_to(f - a);
        if angle > 0.17 && angle < FRAC_PI_2 - 0.17 {
            if let Some(br) = self.sounds[RAILSND_BROUSICKA] {
                world.set_sound_volume(br, 1.0);
                if !world.is_sound_playing(br) {
                    world.set_sound_on(br, true);
                }
                world.update_frame(br);
            }
        }
    }

    fn preduce_movement(&mut self, world: &RailWorld) -> bool {
        if self.metro {
            return false;
        }
        if self.collided {
            self.collided = false;
            return true;
        }
        let reach = (self.brake_dist + 4.3).max(4.0);
        let curve = self.build_curve(world);
        if curve.len() < 2 {
            return false;
        }
        let margin = self.drive_speed * 6.0 + 0.2;
        let front_probe = self.base.dir * 0.2 + self.front_pos;
        let mut best = f32::MAX;

        for act in world.actors.values() {
            if act.actor_type != ACTOR_CAR {
                continue;
            }
            if act.active {
                let speed_v = act.velocity.magnitude();
                let (vel6, radius) = if speed_v < 0.1 {
                    (act.dir * 0.1, 1.0)
                } else {
                    (act.velocity * 6.0, 0.9)
                };
                let car_reach = act.speed * 6.0 + 0.1;
                let dist = (front_probe - act.pos).magnitude();
                if (dist < car_reach + margin || dist < 4.0) && dist < reach {
                    let meet = test_moving_curve(act.pos, vel6, radius, &curve, 1.0);
                    if meet != f32::MAX && (0.0..1.0).contains(&meet) && meet < best {
                        best = meet;
                    }
                }
            } else if act.inactive {
                let car_reach = act.speed * 6.0 + 0.1;
                let dist = (front_probe - act.pos).magnitude();
                if (dist < car_reach + margin || dist < 4.0) && dist < reach {
                    let meet = test_moving_curve(act.pos, act.dir * 0.1, 1.5, &curve, 1.0);
                    if meet != f32::MAX && (0.0..1.0).contains(&meet) && meet < best {
                        best = meet;
                    }
                }
            }
        }
        if best != f32::MAX {
            self.state_time = 0;
            return true;
        }
        false
    }

    fn build_curve(&mut self, world: &RailWorld) -> Vec<CurveSpherePoint> {
        let mut curve = Vec::new();
        let Some(&b0) = self.back_nodes.first() else {
            return curve;
        };
        let reach = self.drive_speed * 6.0 + 0.2;
        self.create_forward_vector(b0, reach, world);
        let start = self.base.dir * 0.2 + self.front_pos;
        curve.push(CurveSpherePoint { pos: start, t: 0.0 });
        let mut rem = reach;
        let Some(mut cur) = world.web_path.nodes.get(b0 as usize).map(|n| n.pos) else {
            return curve;
        };
        let mut pt_pos = start;
        let mut len = (cur - pt_pos).magnitude();
        if len > rem {
            let d = (cur - pt_pos).normalized() * (rem + 0.01).abs();
            curve.push(CurveSpherePoint {
                pos: pt_pos + d,
                t: 1.0,
            });
            return curve;
        }
        rem -= len;
        pt_pos = cur;
        curve.push(CurveSpherePoint {
            pos: pt_pos,
            t: (reach - rem) / reach,
        });
        let mut i = 0usize;
        while i < self.forward_nodes.len() {
            let Some(next_p) = world
                .web_path
                .nodes
                .get(self.forward_nodes[i] as usize)
                .map(|n| n.pos)
            else {
                break;
            };
            cur = next_p;
            len = (cur - pt_pos).magnitude();
            if len >= rem {
                let d = (cur - pt_pos).normalized() * (rem + 0.01).abs();
                curve.push(CurveSpherePoint {
                    pos: pt_pos + d,
                    t: 1.0,
                });
                return curve;
            }
            rem -= len;
            pt_pos = cur;
            curve.push(CurveSpherePoint {
                pos: pt_pos,
                t: (reach - rem) / reach,
            });
            i += 1;
        }
        curve
    }

    fn enumerate(&mut self, world: &mut RailWorld) {
        self.entries.destroy();
        self.seats.destroy();
        self.doors.init();
        self.glass.windows.clear();
        self.dummy_colls.clear();

        let mut dummies = Vec::new();
        if let Some(main_fid) = self.base.frame {
            let child_ids =
                world.collect_children_by_flags(main_fid, ENUMF_VISUAL | ENUMF_DUMMY);
            for cid in child_ids {
                if let Some(cf) = world.frames.get(&cid) {
                    cb_enum_dummies(cf, &mut dummies);
                }
            }
        }

        let mut last_row = RailSeatRow::default();
        while !dummies.is_empty() {
            let first = dummies[0];
            match first.dummy_type {
                RDUMMY_COLL => {
                    if let Some(df) = world.frames.get(&first.frame) {
                        let scale = df.world_scale;
                        let bbox = BBox {
                            min: df.dummy_bbox.min.mul_component(scale),
                            max: df.dummy_bbox.max.mul_component(scale),
                        };
                        let radius = scale.x.max(scale.y.max(scale.z));
                        let m = df.local_matrix;
                        let inv = m.inverted();
                        let cid = world.dyn_insert(DynCollObject {
                            coll_type: DYNCOLL_OBB,
                            frame: Some(first.frame),
                            owner_actor: Some(self.base.actor_id),
                            bbox,
                            bsphere: BSphere {
                                pos: df.pos,
                                radius,
                            },
                            matrix: m,
                            inv_matrix: inv,
                            flags: 0,
                            ..DynCollObject::default()
                        });
                        self.dummy_colls.push(cid);
                        for dc in &mut self.dyn_colls {
                            dc.push(cid);
                        }
                    }
                    dummies.remove(0);
                }
                RDUMMY_ENTRY => {
                    let pair = dummies
                        .iter()
                        .enumerate()
                        .skip(1)
                        .find(|(_, d)| d.dummy_type == RDUMMY_ENTRY && d.num == first.num)
                        .map(|(idx, &d)| (idx, d));
                    if let Some((j, second)) = pair {
                        let p0 = world
                            .frames
                            .get(&first.frame)
                            .map_or(Vec3::ZERO, |f| f.pos);
                        let p1 = world
                            .frames
                            .get(&second.frame)
                            .map_or(Vec3::ZERO, |f| f.pos);
                        if first.side == 0 {
                            // Faithful to PC C_railway.cpp:3751 quirk: side 0 adds last_row to seats.
                            self.seats.add_row(last_row.clone());
                        }
                        if first.side == 1 {
                            self.entries.add_entry(RailEntry {
                                inner_pos: p0,
                                outer_pos: p1,
                            });
                        }
                        dummies.remove(j);
                        dummies.remove(0);
                    } else {
                        dummies.remove(0);
                    }
                }
                RDUMMY_ROW => {
                    let pair = dummies
                        .iter()
                        .enumerate()
                        .skip(1)
                        .find(|(_, d)| d.dummy_type == RDUMMY_ROW && d.num == first.num)
                        .map(|(idx, &d)| (idx, d));
                    if let Some((j, second)) = pair {
                        let p0 = world
                            .frames
                            .get(&first.frame)
                            .map_or(Vec3::ZERO, |f| f.pos);
                        let p1 = world
                            .frames
                            .get(&second.frame)
                            .map_or(Vec3::ZERO, |f| f.pos);
                        let mut row = RailSeatRow::default();
                        if first.side == 0 {
                            row.start = p0;
                            row.end = p1;
                            self.seats.add_row(row.clone());
                        }
                        if first.side == 1 {
                            row.end = p0;
                            row.start = p1;
                            self.seats.add_row(row.clone());
                        }
                        last_row = row;
                        dummies.remove(j);
                        dummies.remove(0);
                    } else {
                        dummies.remove(0);
                    }
                }
                RDUMMY_DOOR => {
                    let right = first.side == 0;
                    if first.side == 0 || first.side == 1 {
                        self.doors.add_frame(first.frame, right);
                        let leaf_name = world
                            .frames
                            .get(&first.frame)
                            .map(|f| {
                                match f.name.find('.') {
                                    Some(dot) => f.name[dot + 1..].to_string(),
                                    None => f.name.clone(),
                                }
                            })
                            .unwrap_or_default();
                        for w in 0..self.num_wagons {
                            if let Some(wfid) = self.wagon_frames.get(w).copied().flatten() {
                                if let Some(leaf) =
                                    world.find_child_frame(wfid, &leaf_name, ENUMF_ALL)
                                {
                                    self.doors.add_frame(leaf, right);
                                }
                            }
                        }
                    }
                    dummies.remove(0);
                }
                RDUMMY_GLASS => {
                    self.glass.add_window(RailWindow::new(first.frame, 0));
                    dummies.remove(0);
                }
                _ => {
                    dummies.remove(0);
                }
            }
        }

        for w in 0..self.num_wagons {
            if let Some(wfid) = self.wagon_frames.get(w).copied().flatten() {
                let mut w_dummies = Vec::new();
                let child_ids =
                    world.collect_children_by_flags(wfid, ENUMF_VISUAL | ENUMF_DUMMY);
                for cid in child_ids {
                    if let Some(cf) = world.frames.get(&cid) {
                        cb_enum_dummies_vagons(cf, &mut w_dummies);
                    }
                }
                for wd in w_dummies {
                    if wd.dummy_type == RDUMMY_GLASS {
                        self.glass
                            .add_window(RailWindow::new(wd.frame, (w + 1) as i32));
                    }
                }
            }
        }
    }

    fn enum_lights_for_frame(&mut self, parent_fid: FrameId, world: &mut RailWorld) {
        let child_ids = world.collect_children_by_flags(parent_fid, ENUMF_ALL);
        let night = world.night_mission;
        let high_fx = world.game_effects > OPTION_MEDIUM;
        for cid in child_ids {
            let prop = world
                .frames
                .get(&cid)
                .map(|f| f.property.clone())
                .unwrap_or_default();
            if prop.eq_ignore_ascii_case("RAIL_LIGHT_ON") {
                world.set_frame_on(cid, night);
            }
            if prop.eq_ignore_ascii_case("RAIL_LIGHT_OFF") {
                world.set_frame_on(cid, !night);
            }
            if prop.eq_ignore_ascii_case("RAIL_PROJECTOR") {
                if night && high_fx {
                    let (fpos, frot) = world
                        .frames
                        .get(&cid)
                        .map_or((Vec3::ZERO, Quat::IDENTITY), |f| (f.pos, f.rot));
                    let (pmat, pparent) = world
                        .frames
                        .get(&parent_fid)
                        .map_or((Mat4::IDENTITY, None), |f| (f.world_matrix, f.parent));
                    let pid = world.create_frame(FRAME_VISUAL, "rail_projector");
                    if let Some(pf) = world.frames.get_mut(&pid) {
                        pf.pos = fpos.mul_mat4(&pmat);
                        pf.rot = frot.rotate_by_matrix(&pmat);
                        pf.scale = Vec3::new(4.0, 10.0, 9.0);
                        pf.on = true;
                        pf.projector = Some(SimProjectorState {
                            texture: "railprojector.bmp".to_string(),
                            color: Vec3::new(1.0, 1.0, 1.0),
                            orthogonal: true,
                            mode: PROJECTOR_MODE_ADD_FADE,
                        });
                    }
                    world.link_frame(pid, pparent);
                    world.update_frame(pid);
                    self.lights.push(RailLight {
                        pos: fpos,
                        rot: frot,
                        frame: pid,
                        parent: parent_fid,
                    });
                } else {
                    world.set_frame_on(cid, false);
                }
            }
        }
    }

    fn sync_world_snapshot(&self, world: &mut RailWorld) {
        let fpos = self
            .base
            .frame
            .and_then(|fid| world.frames.get(&fid))
            .map_or(self.base.pos, |f| f.pos);
        let tail_pos = if self.num_wagons > 0 {
            self.wagon_frames
                .get(self.num_wagons - 1)
                .copied()
                .flatten()
                .and_then(|fid| world.frames.get(&fid))
                .map_or(fpos, |f| f.pos)
        } else {
            fpos
        };
        world.rail_snapshots.insert(
            self.base.actor_id,
            RailAheadSnapshot {
                first_back_node: self.back_nodes.first().map(|&n| n as usize),
                frame_pos: fpos,
                last_wagon_pos: tail_pos,
            },
        );
    }

    fn find_vehicle_ahead(&mut self, world: &RailWorld) {
        if let Some(&start_u32) = self.back_nodes.first() {
            let start = start_u32 as usize;
            let next_open = |idx: usize| -> usize {
                world
                    .web_path
                    .nodes
                    .get(idx)
                    .and_then(|n| n.conns.iter().find(|c| (c.flags & WEBF_ONEWAY) == 0))
                    .map_or(idx, |c| c.node as usize)
            };
            let mut node = next_open(start);
            let mut steps = 0usize;
            while node != start && steps < MAX_WALK_STEPS {
                steps += 1;
                for &other_id in &world.rlws {
                    if let Some(snap) = world.rail_snapshots.get(&other_id) {
                        if snap.first_back_node == Some(node) {
                            self.ahead = Some(other_id);
                            return;
                        }
                    }
                }
                let next = next_open(node);
                if next == node {
                    break;
                }
                node = next;
            }
        }
        if self.ahead.is_none() {
            self.ahead = Some(self.base.actor_id);
        }
    }

    fn stop_behind_vehicle_ahead(&mut self, world: &mut RailWorld) {
        let Some(ahead_id) = self.ahead else {
            return;
        };
        if ahead_id == self.base.actor_id || self.rlw_state == RLW_FOLLOW {
            return;
        }
        let my_pos = self
            .base
            .frame
            .and_then(|fid| world.frames.get(&fid))
            .map_or(self.base.pos, |f| f.pos);
        let Some(ahead_tail) = world
            .rail_snapshots
            .get(&ahead_id)
            .map(|s| s.last_wagon_pos)
        else {
            return;
        };
        if (my_pos - ahead_tail).magnitude2() < 40.0 * 40.0 {
            self.saved_rlw_state = self.rlw_state;
            self.set_rlw_state(RLW_FOLLOW, world);
        }
    }
}

fn test_moving_curve(
    pos: Vec3,
    vel: Vec3,
    radius: f32,
    curve: &[CurveSpherePoint],
    curve_radius: f32,
) -> f32 {
    if curve.len() < 2 {
        return f32::MAX;
    }
    let mut best = 1000.0_f32;
    for pair in curve.windows(2) {
        let a = pair[0];
        let a1 = pair[1];
        let dt = a1.t - a.t;
        let t = test_sphere_sphere(
            MovingSphere {
                pos: pos + vel * a.t,
                delta: vel * dt,
                radius,
            },
            MovingSphere {
                pos: a.pos,
                delta: a1.pos - a.pos,
                radius: curve_radius,
            },
        ) * dt
            + a.t;
        if t >= 0.0 {
            if t < best {
                best = t;
            } else {
                break;
            }
        }
    }
    best
}

// ============================================================================
// `C_turnout` Core Port (8 missing VC6 functions)
// ============================================================================

/// Behavioral parity state for `C_turnout` (`game/vehicles/C_turnout.h`, `.cpp`).
#[derive(Debug, Clone)]
pub struct TurnoutCore {
    pub base: ActorBase,
    pub max_angle: f32,
    pub turn_speed: f32,
    pub sound_id: i32,
    pub node_id: u32,
    pub rail1_node_id: u32,
    pub rail2_node_id: u32,
    pub rail1_name: [u8; 32],
    pub rail2_name: [u8; 32],
    pub switched: bool,
    pub rot_matrix: Mat4,
    pub angle: f32,
    pub coll_id: Option<CollId>,
    pub coll_bsphere_pos: Vec3,
    pub state: i32,
    pub sound: Option<FrameId>,
    pub rail1_frame: Option<FrameId>,
    pub rail2_frame: Option<FrameId>,
}

impl TurnoutCore {
    /// Matches `C_turnout::C_turnout()` (`game/vehicles/C_turnout.cpp:20`).
    pub fn new(actor_id: ActorId) -> Self {
        let mut rail1_name = [0u8; 32];
        let mut rail2_name = [0u8; 32];
        copy_fixed_str32(&mut rail1_name, "rail1");
        copy_fixed_str32(&mut rail2_name, "rail2");
        Self {
            base: ActorBase::new(actor_id, ACTOR_TURNOUT),
            max_angle: 0.5,
            turn_speed: 0.004,
            sound_id: 0x85,
            node_id: 0x7b,
            rail1_node_id: 0x7c,
            rail2_node_id: 0x7d,
            rail1_name,
            rail2_name,
            switched: false,
            rot_matrix: Mat4::IDENTITY,
            angle: 0.0,
            coll_id: None,
            coll_bsphere_pos: Vec3::ZERO,
            state: TURNOUT_RAIL1,
            sound: None,
            rail1_frame: None,
            rail2_frame: None,
        }
    }

    /// Faithful port of `C_turnout::Init` (`game/vehicles/C_turnout.cpp:45`, VA `0x0047c760`, RVA `0x7c760`).
    pub fn init(&mut self, frm: Option<FrameId>, world: &mut RailWorld) -> bool {
        if frm.is_none() {
            return false;
        }
        self.base.init(frm, world)
    }

    /// Faithful port of `C_turnout::SaveData` (`game/vehicles/C_turnout.cpp:54`, VA `0x004bc4a0`, RVA `0xbc4a0`).
    ///
    /// Serializes the exact 90-byte mission chunk (`version`, `switched`, `max_angle`, `turn_speed`,
    /// `sound_id`, `node_id`, `rail1_node_id`, `rail2_node_id`, `rail1_name[32]`, `rail2_name[32]`).
    pub fn save_data(&self, out: &mut Vec<u8>) -> bool {
        let version: u8 = 0;
        out.push(version);
        out.push(u8::from(self.switched));
        out.extend_from_slice(&self.max_angle.to_le_bytes());
        out.extend_from_slice(&self.turn_speed.to_le_bytes());
        out.extend_from_slice(&self.sound_id.to_le_bytes());
        out.extend_from_slice(&self.node_id.to_le_bytes());
        out.extend_from_slice(&self.rail1_node_id.to_le_bytes());
        out.extend_from_slice(&self.rail2_node_id.to_le_bytes());
        out.extend_from_slice(&self.rail1_name);
        out.extend_from_slice(&self.rail2_name);
        true
    }

    /// Companion loader matching `C_turnout::LoadData` (`game/vehicles/C_turnout.cpp:71`).
    pub fn load_data(&mut self, buf: &[u8], off: &mut usize) -> bool {
        let Some(_version) = read_u8(buf, off) else {
            return false;
        };
        let Some(switched_b) = read_u8(buf, off) else {
            return false;
        };
        let Some(max_angle) = read_f32_le(buf, off) else {
            return false;
        };
        let Some(turn_speed) = read_f32_le(buf, off) else {
            return false;
        };
        let Some(sound_id) = read_i32_le(buf, off) else {
            return false;
        };
        let Some(node_id) = read_u32_le(buf, off) else {
            return false;
        };
        let Some(rail1_node_id) = read_u32_le(buf, off) else {
            return false;
        };
        let Some(rail2_node_id) = read_u32_le(buf, off) else {
            return false;
        };
        let Some(r1) = buf.get(*off..*off + 32) else {
            return false;
        };
        *off += 32;
        let Some(r2) = buf.get(*off..*off + 32) else {
            return false;
        };
        *off += 32;
        self.switched = switched_b != 0;
        self.max_angle = max_angle;
        self.turn_speed = turn_speed;
        self.sound_id = sound_id;
        self.node_id = node_id;
        self.rail1_node_id = rail1_node_id;
        self.rail2_node_id = rail2_node_id;
        self.rail1_name.copy_from_slice(r1);
        self.rail2_name.copy_from_slice(r2);
        true
    }

    /// Faithful port of `C_turnout::DuplicateFrom` (`game/vehicles/C_turnout.cpp:89`, VA `0x004bc830`, RVA `0xbc830`).
    pub fn duplicate_from(&mut self, other: &Self) {
        self.switched = other.switched;
        self.max_angle = other.max_angle;
        self.turn_speed = other.turn_speed;
        self.sound_id = other.sound_id;
        self.node_id = other.node_id;
        self.rail1_node_id = other.rail1_node_id;
        self.rail2_node_id = other.rail2_node_id;
        let r1 = read_fixed_str32(&other.rail1_name);
        let r2 = read_fixed_str32(&other.rail2_name);
        copy_fixed_str32(&mut self.rail1_name, &r1);
        copy_fixed_str32(&mut self.rail2_name, &r2);
    }

    /// Helper matching `C_turnout::NodesOK` (`game/vehicles/C_turnout.cpp:323`).
    pub fn nodes_ok(&self, world: &RailWorld) -> Option<(usize, usize, usize)> {
        let node = world.web_path.find_node_id(self.node_id)?;
        let rail1 = world.web_path.find_node_id(self.rail1_node_id)?;
        let rail2 = world.web_path.find_node_id(self.rail2_node_id)?;
        if node == rail1 || node == rail2 || rail1 == rail2 {
            return None;
        }
        Some((node, rail1, rail2))
    }

    /// Helper matching `C_turnout::SetCollPos` (`game/vehicles/C_turnout.cpp:312`).
    pub fn set_coll_pos(&mut self) {
        let y = Vec3::UNIT_Y.mul_mat4(&self.rot_matrix);
        self.coll_bsphere_pos = self.base.pos + y * 0.8;
    }

    /// Helper matching `C_turnout::Start` (`game/vehicles/C_turnout.cpp:277`).
    pub fn start(&mut self, world: &mut RailWorld) {
        match self.state {
            TURNOUT_RAIL1 => self.state = TURNOUT_TO_RAIL2,
            TURNOUT_RAIL2 => self.state = TURNOUT_TO_RAIL1,
            _ => return,
        }
        if let Some(sid) = self.sound {
            if let Some(snd) = world.frames.get_mut(&sid).and_then(|f| f.sound.as_mut()) {
                snd.curr_time = 0;
            }
            world.set_sound_on(sid, true);
        }
    }

    /// Faithful port of `C_turnout::GameInit` (`game/vehicles/C_turnout.cpp:107`, VA `0x004bc8c0`, RVA `0xbc8c0`).
    ///
    /// Resolves `rail1_frame` / `rail2_frame`, sets initial swing angle and rail visibility,
    /// connects the active path node edge, inserts the 0.2 m sphere collision, builds the switch
    /// sound, and registers the `USING_ACTION_USE_SWITCH` using object.
    pub fn game_init(&mut self, world: &mut RailWorld) {
        self.base.game_init(world);
        let r1_name = read_fixed_str32(&self.rail1_name);
        let r2_name = read_fixed_str32(&self.rail2_name);
        self.rail1_frame = world.find_frame_by_name(&r1_name);
        self.rail2_frame = world.find_frame_by_name(&r2_name);

        if let Some(fid) = self.base.frame {
            if let Some(f) = world.frames.get(&fid) {
                self.base.dir = f.get_dir();
            }
        }

        if !self.switched {
            self.state = TURNOUT_RAIL1;
            self.angle = self.max_angle;
            if let Some(fid) = self.base.frame {
                if let Some(f) = world.frames.get_mut(&fid) {
                    f.set_dir(self.base.dir, self.max_angle);
                }
            }
            if let Some(r2) = self.rail2_frame {
                world.set_frame_on(r2, false);
            }
            if let Some(r1) = self.rail1_frame {
                world.set_frame_on(r1, true);
            }
            if let Some((node, rail1_node, _)) = self.nodes_ok(world) {
                world.web_path.create_connect(node, rail1_node);
                world.web_path.flip_one_way(rail1_node, node, false);
            }
        } else {
            self.state = TURNOUT_RAIL2;
            self.angle = -self.max_angle;
            if let Some(fid) = self.base.frame {
                if let Some(f) = world.frames.get_mut(&fid) {
                    f.set_dir(self.base.dir, -self.max_angle);
                }
            }
            if let Some(r1) = self.rail1_frame {
                world.set_frame_on(r1, false);
            }
            if let Some(r2) = self.rail2_frame {
                world.set_frame_on(r2, true);
            }
            if let Some((node, _, rail2_node)) = self.nodes_ok(world) {
                world.web_path.create_connect(node, rail2_node);
                world.web_path.flip_one_way(rail2_node, node, false);
            }
        }

        if let Some(fid) = self.base.frame {
            world.update_frame(fid);
            if let Some(f) = world.frames.get(&fid) {
                self.rot_matrix = f.rot.rotation_matrix();
            }
        }
        self.set_coll_pos();
        let coll = DynCollObject {
            coll_type: DYNCOLL_SPHERE,
            frame: self.base.frame,
            owner_actor: Some(self.base.actor_id),
            bsphere: BSphere {
                pos: self.coll_bsphere_pos,
                radius: 0.2,
            },
            flags: 0,
            ..DynCollObject::default()
        };
        self.coll_id = Some(world.dyn_insert(coll));

        let sid = world.create_frame(FRAME_SOUND, "turnout_sound");
        if world.construct_sound(sid, self.sound_id) {
            world.set_sound_on(sid, false);
            if let Some(s) = world.frames.get_mut(&sid).and_then(|f| f.sound.as_mut()) {
                s.looping = false;
            }
            world.link_frame(sid, self.base.frame);
            self.sound = Some(sid);
        } else {
            world.release_frame(sid);
            self.sound = None;
        }

        let world_pos = self
            .base
            .frame
            .and_then(|fid| world.frames.get(&fid))
            .map_or(self.base.pos, SimFrame::world_pos);
        world.add_using_object(UsingObjectEntry {
            actor_id: self.base.actor_id,
            tag: 0,
            pos: world_pos,
            radius_sq: 1.5,
            matrix_frame: None,
            flags: 0,
            frame: None,
            item_id: GAMEITEM_SPECIAL_ACTION,
            action_id: USING_ACTION_USE_SWITCH,
        });
    }

    /// Faithful port of `C_turnout::GameDone` (`game/vehicles/C_turnout.cpp:184`, VA `0x004bcd40`, RVA `0xbcd40`).
    ///
    /// Restores base actor placement, erases collision, releases switch sound, removes the using
    /// object, and restores the web connection to its pre-`GameInit` state.
    pub fn game_done(&mut self, world: &mut RailWorld) {
        self.base.game_done(world);
        if let Some(cid) = self.coll_id.take() {
            world.dyn_erase(cid);
        }
        if let Some(sid) = self.sound.take() {
            world.release_frame(sid);
        }
        world.del_using_object(self.base.actor_id, 0);
        if self.state != TURNOUT_RAIL1 && self.state != TURNOUT_TO_RAIL2 {
            if let Some((node, _, rail2_node)) = self.nodes_ok(world) {
                world.web_path.create_connect(node, rail2_node);
            }
        } else if let Some((node, rail1_node, _)) = self.nodes_ok(world) {
            world.web_path.create_connect(node, rail1_node);
        }
    }

    /// Faithful port of `C_turnout::AI` (`game/vehicles/C_turnout.cpp:208`, VA `0x004bce10`, RVA `0xbce10`).
    ///
    /// Swings `angle` toward `-max_angle` (`TURNOUT_TO_RAIL2`) or `+max_angle` (`TURNOUT_TO_RAIL1`);
    /// upon reaching the target stop, switches rail frames, rewires the path web, and invokes
    /// `C_wagon::RecompileNewPath()`.
    pub fn ai(&mut self, time: u32, world: &mut RailWorld) {
        match self.state {
            TURNOUT_TO_RAIL2 => {
                self.angle -= time as f32 * self.turn_speed;
                if self.angle < -self.max_angle {
                    self.angle = -self.max_angle;
                    self.state = TURNOUT_RAIL2;
                    if let Some(r2) = self.rail2_frame {
                        world.set_frame_on(r2, true);
                    }
                    if let Some(r1) = self.rail1_frame {
                        world.set_frame_on(r1, false);
                    }
                    if let Some((node, rail1_node, rail2_node)) = self.nodes_ok(world) {
                        world.web_path.create_connect(node, rail1_node);
                        world.web_path.create_connect(node, rail2_node);
                        world.web_path.flip_one_way(rail2_node, node, false);
                        world.wagon_recompile_count =
                            world.wagon_recompile_count.saturating_add(1);
                    }
                }
                if let Some(fid) = self.base.frame {
                    if let Some(f) = world.frames.get_mut(&fid) {
                        f.set_dir(self.base.dir, self.angle);
                    }
                }
            }
            TURNOUT_TO_RAIL1 => {
                self.angle += time as f32 * self.turn_speed;
                if self.angle > self.max_angle {
                    self.angle = self.max_angle;
                    self.state = TURNOUT_RAIL1;
                    if let Some(r2) = self.rail2_frame {
                        world.set_frame_on(r2, false);
                    }
                    if let Some(r1) = self.rail1_frame {
                        world.set_frame_on(r1, true);
                    }
                    if let Some((node, rail1_node, rail2_node)) = self.nodes_ok(world) {
                        world.web_path.create_connect(node, rail1_node);
                        world.web_path.create_connect(node, rail2_node);
                        world.web_path.flip_one_way(rail1_node, node, false);
                        world.wagon_recompile_count =
                            world.wagon_recompile_count.saturating_add(1);
                    }
                }
                if let Some(fid) = self.base.frame {
                    if let Some(f) = world.frames.get_mut(&fid) {
                        f.set_dir(self.base.dir, self.angle);
                    }
                }
            }
            _ => {}
        }
    }

    /// Faithful port of `C_turnout::Update` (`game/vehicles/C_turnout.cpp:263`, VA `0x004bcfe0`, RVA `0xbcfe0`).
    pub fn update(&mut self, _time: u32, world: &mut RailWorld) {
        if let Some(fid) = self.base.frame {
            world.update_frame(fid);
            if let Some(f) = world.frames.get(&fid) {
                self.rot_matrix = f.rot.rotation_matrix();
            }
        }
        self.set_coll_pos();
        if let Some(cid) = self.coll_id {
            world.dyn_update(cid, self.coll_bsphere_pos, None, None);
        }
        if let Some(fid) = self.base.frame {
            if let Some(f) = world.frames.get(&fid) {
                self.base.pos = f.pos;
                self.base.dir = f.get_dir();
            }
        }
    }

    /// Companion saver matching `C_turnout::SaveGameSave` (`game/vehicles/C_turnout.cpp:340`).
    pub fn save_game_save(&self, out: &mut Vec<u8>, world: &RailWorld) -> bool {
        if !self.base.save_game_save(out, world) {
            return false;
        }
        out.push(TURNOUT_SAVEGAME_VERSION);
        out.extend_from_slice(&[0u8; 3]); // struct alignment padding before int state
        out.extend_from_slice(&self.state.to_le_bytes());
        out.extend_from_slice(&[0u8; 4]); // unknown_8[4]
        out.extend_from_slice(&self.angle.to_le_bytes());
        true
    }

    /// Faithful port of `C_turnout::SaveGameLoad` (`game/vehicles/C_turnout.cpp:352`, VA `0x004bd470`, RVA `0xbd470`).
    ///
    /// Restores the base actor and 16-byte `S_turnout_savegame`, undoes the previous web
    /// connection, applies the saved `state` and `angle`, updates rail frames and web
    /// connections, and runs `Update(0)`.
    pub fn save_game_load(&mut self, buf: &[u8], off: &mut usize, world: &mut RailWorld) -> bool {
        if !self.base.save_game_load(buf, off, world) {
            return false;
        }
        let Some(version) = read_u8(buf, off) else {
            return false;
        };
        if buf.get(*off..*off + 3).is_none() {
            return false;
        }
        *off += 3;
        let Some(saved_state) = read_i32_le(buf, off) else {
            return false;
        };
        if buf.get(*off..*off + 4).is_none() {
            return false;
        }
        *off += 4;
        let Some(saved_angle) = read_f32_le(buf, off) else {
            return false;
        };
        if version != TURNOUT_SAVEGAME_VERSION {
            return false;
        }

        // Disconnect previous branch before loading new state.
        if self.state == TURNOUT_RAIL1 || self.state == TURNOUT_TO_RAIL2 {
            if let Some((node, rail1_node, _)) = self.nodes_ok(world) {
                world.web_path.create_connect(node, rail1_node);
            }
        } else if let Some((node, _, rail2_node)) = self.nodes_ok(world) {
            world.web_path.create_connect(node, rail2_node);
        }

        self.state = saved_state;
        self.angle = saved_angle;
        if let Some(fid) = self.base.frame {
            if let Some(f) = world.frames.get_mut(&fid) {
                f.set_dir(self.base.dir, self.angle);
            }
        }

        if self.state == TURNOUT_TO_RAIL2 || self.state == TURNOUT_RAIL1 {
            if let Some(r2) = self.rail2_frame {
                world.set_frame_on(r2, false);
            }
            if let Some(r1) = self.rail1_frame {
                world.set_frame_on(r1, true);
            }
            if let Some((node, rail1_node, _)) = self.nodes_ok(world) {
                world.web_path.create_connect(node, rail1_node);
                world.web_path.flip_one_way(rail1_node, node, false);
            }
        } else {
            if let Some(r2) = self.rail2_frame {
                world.set_frame_on(r2, true);
            }
            if let Some(r1) = self.rail1_frame {
                world.set_frame_on(r1, false);
            }
            if let Some((node, _, rail2_node)) = self.nodes_ok(world) {
                world.web_path.create_connect(node, rail2_node);
                world.web_path.flip_one_way(rail2_node, node, false);
            }
        }

        self.update(0, world);
        true
    }
}

// ============================================================================
// `C_wagon` Core Port (6 missing VC6 functions)
// ============================================================================

/// Behavioral parity state for `C_wagon` (`game/vehicles/C_wagon.h`, `.cpp`).
#[derive(Debug, Clone)]
pub struct WagonCore {
    pub base: ActorBase,
    pub node_dir: Vec3,
    pub back_nodes: Vec<u32>,
    pub back_dist: f32,
    pub front_pos: Vec3,
    pub back_pos: Vec3,
    pub forward_nodes: Vec<u32>,
    pub wagon_angles: Vec<f32>,
    pub wagon_pos: Vec<Vec3>,
    pub wagon_dirs: Vec<Vec3>,
    pub wagon_frames: Vec<Option<FrameId>>,
    pub pos_deltas: Vec<Vec3>,
    pub dir_deltas: Vec<Vec3>,
    pub safe_speed: f32,
    pub drive_speed: f32,
    pub stopped: bool,
    pub stop_time: u32,
    pub coll_id: Option<CollId>,
    pub coll_matrix: Mat4,
    pub found_next: bool,
    pub wheel_frames: Vec<FrameId>,
    pub inv_wheel_radius: f32,
    pub num_wagons: usize,
    pub vehicle_length: f32,
    pub wagon_length: f32,
    pub max_speed: f32,
    pub acceleration: f32,
    pub sound: Option<FrameId>,
    pub event_actor: Option<ActorId>,
    pub event_id: i32,
    pub deactivate_count: i32,
    pub blocker: Option<ActorId>,
}

impl WagonCore {
    /// Matches `C_wagon::C_wagon()` (`game/vehicles/C_wagon.cpp:32`).
    pub fn new(actor_id: ActorId) -> Self {
        Self {
            base: ActorBase::new(actor_id, ACTOR_WAGON),
            node_dir: Vec3::ZERO,
            back_nodes: Vec::new(),
            back_dist: 0.0,
            front_pos: Vec3::ZERO,
            back_pos: Vec3::ZERO,
            forward_nodes: Vec::new(),
            wagon_angles: Vec::new(),
            wagon_pos: Vec::new(),
            wagon_dirs: Vec::new(),
            wagon_frames: Vec::new(),
            pos_deltas: Vec::new(),
            dir_deltas: Vec::new(),
            safe_speed: 0.0,
            drive_speed: 0.0,
            stopped: false,
            stop_time: 0,
            coll_id: None,
            coll_matrix: Mat4::IDENTITY,
            found_next: false,
            wheel_frames: Vec::new(),
            inv_wheel_radius: 1.0,
            num_wagons: 0,
            vehicle_length: 5.2,
            wagon_length: 9.4,
            max_speed: 5.0,
            acceleration: 0.5,
            sound: None,
            event_actor: None,
            event_id: 0,
            deactivate_count: 0,
            blocker: None,
        }
    }

    /// Faithful port of `C_wagon::Init` (`game/vehicles/C_wagon.cpp:50`, VA `0x004393a0`, RVA `0x393a0`).
    pub fn init(&mut self, frm: Option<FrameId>, world: &mut RailWorld) -> bool {
        self.base.init(frm, world)
    }

    /// Faithful port of `C_wagon::DuplicateFrom` (`game/vehicles/C_wagon.cpp:178`, VA `0x00443860`, RVA `0x43860`).
    ///
    /// Delegates directly to `C_actor::DuplicateFrom`, which is a deliberate no-op in `Game.exe`.
    pub fn duplicate_from(&mut self, _other: &Self) {}

    /// Faithful port of `C_wagon::SaveGameSave` (`game/vehicles/C_wagon.cpp:78`, VA `0x004f1cf0`, RVA `0xf1cf0`).
    ///
    /// Writes the 13-byte `C_actor` savegame header, the packed 0x5f-byte `S_wagon_savegame`
    /// record, then the `forward_nodes` (`u32` LE) and `back_nodes` (`u32` LE) arrays.
    pub fn save_game_save(&self, out: &mut Vec<u8>, world: &RailWorld) -> bool {
        if !self.base.save_game_save(out, world) {
            return false;
        }
        let blocker_number = self
            .blocker
            .and_then(|bid| world.actors.get(&bid))
            .map_or(-1_i32, |a| a.number);
        let event_actor_number = self
            .event_actor
            .and_then(|eid| world.actors.get(&eid))
            .map_or(-1_i32, |a| a.number);
        let num_forward_nodes = self.forward_nodes.len() as u16;
        let num_back_nodes = self.back_nodes.len() as u16;

        out.push(WAGON_SAVEGAME_VERSION);
        write_vec3_le(out, self.base.pos);
        write_vec3_le(out, self.base.dir);
        write_vec3_le(out, self.front_pos);
        write_vec3_le(out, self.back_pos);
        out.extend_from_slice(&self.safe_speed.to_le_bytes());
        out.extend_from_slice(&self.drive_speed.to_le_bytes());
        out.push(u8::from(self.stopped));
        out.extend_from_slice(&self.stop_time.to_le_bytes());
        out.push(u8::from(self.found_next));
        out.extend_from_slice(&self.deactivate_count.to_le_bytes());
        out.extend_from_slice(&blocker_number.to_le_bytes());
        out.extend_from_slice(&event_actor_number.to_le_bytes());
        out.extend_from_slice(&self.event_id.to_le_bytes());
        out.extend_from_slice(&num_forward_nodes.to_le_bytes());
        out.extend_from_slice(&num_back_nodes.to_le_bytes());
        write_vec3_le(out, self.node_dir);

        for &n in &self.forward_nodes {
            out.extend_from_slice(&n.to_le_bytes());
        }
        for &n in &self.back_nodes {
            out.extend_from_slice(&n.to_le_bytes());
        }
        true
    }

    /// Companion loader matching `C_wagon::SaveGameLoad` (`game/vehicles/C_wagon.cpp:117`).
    pub fn save_game_load(&mut self, buf: &[u8], off: &mut usize, world: &mut RailWorld) -> bool {
        if !self.base.save_game_load(buf, off, world) {
            return false;
        }
        let Some(version) = read_u8(buf, off) else {
            return false;
        };
        if version != WAGON_SAVEGAME_VERSION {
            return false;
        }
        let Some(pos) = read_vec3_le(buf, off) else {
            return false;
        };
        let Some(dir) = read_vec3_le(buf, off) else {
            return false;
        };
        let Some(front_pos) = read_vec3_le(buf, off) else {
            return false;
        };
        let Some(back_pos) = read_vec3_le(buf, off) else {
            return false;
        };
        let Some(safe_speed) = read_f32_le(buf, off) else {
            return false;
        };
        let Some(drive_speed) = read_f32_le(buf, off) else {
            return false;
        };
        let Some(stopped_b) = read_u8(buf, off) else {
            return false;
        };
        let Some(stop_time) = read_u32_le(buf, off) else {
            return false;
        };
        let Some(found_next_b) = read_u8(buf, off) else {
            return false;
        };
        let Some(deactivate_count) = read_i32_le(buf, off) else {
            return false;
        };
        let Some(blocker_num) = read_i32_le(buf, off) else {
            return false;
        };
        let Some(event_actor_num) = read_i32_le(buf, off) else {
            return false;
        };
        let Some(event_id) = read_i32_le(buf, off) else {
            return false;
        };
        let Some(num_fwd) = read_u16_le(buf, off) else {
            return false;
        };
        let Some(num_back) = read_u16_le(buf, off) else {
            return false;
        };
        let Some(node_dir) = read_vec3_le(buf, off) else {
            return false;
        };

        let mut fwd = Vec::with_capacity(usize::from(num_fwd));
        for _ in 0..num_fwd {
            let Some(n) = read_u32_le(buf, off) else {
                return false;
            };
            fwd.push(n);
        }
        let mut back = Vec::with_capacity(usize::from(num_back));
        for _ in 0..num_back {
            let Some(n) = read_u32_le(buf, off) else {
                return false;
            };
            back.push(n);
        }

        self.base.pos = pos;
        self.base.dir = dir;
        self.front_pos = front_pos;
        self.back_pos = back_pos;
        self.safe_speed = safe_speed;
        self.drive_speed = drive_speed;
        self.stopped = stopped_b != 0;
        self.stop_time = stop_time;
        self.found_next = found_next_b != 0;
        self.deactivate_count = deactivate_count;
        self.blocker = world
            .actors
            .values()
            .find(|a| a.number == blocker_num && a.actor_type == ACTOR_WAGON)
            .map(|a| a.actor_id);
        self.event_id = event_id;
        self.event_actor = world
            .actors
            .values()
            .find(|a| {
                a.number == event_actor_num
                    && (a.actor_type == ACTOR_DETECTOR || a.actor_type == ACTOR_ENTITY)
            })
            .map(|a| a.actor_id);
        self.node_dir = node_dir;
        self.forward_nodes = fwd;
        self.back_nodes = back;
        true
    }

    /// Faithful port of `C_wagon::GameInit` (`game/vehicles/C_wagon.cpp:698`, VA `0x004f4d70`, RVA `0xf4d70`).
    ///
    /// Allocates carriage arrays and opens carriage models, sets path bounds and initial
    /// front/back positions, opens looping `"nadzemka.wav"` point sound, registers the OBB
    /// collision, sets `deactivate_count = 2`, and discovers `"kolo*"` wheel frames to compute
    /// `inv_wheel_radius`.
    pub fn game_init(&mut self, world: &mut RailWorld) {
        self.base.game_init(world);
        self.node_dir.zero();
        let total = self.num_wagons + 1;
        self.wagon_angles = vec![0.0; total];
        self.wagon_angles[0] = world.rnd_f32() * PI;
        self.pos_deltas = vec![Vec3::ZERO; total];
        self.dir_deltas = vec![Vec3::ZERO; total];

        if let Some(fid) = self.base.frame {
            world.debustize_frame(fid);
        }

        self.wagon_frames.clear();
        self.wagon_pos.clear();
        self.wagon_dirs.clear();
        if self.num_wagons > 0 {
            let (main_file, main_name) = self
                .base
                .frame
                .and_then(|fid| world.frames.get(&fid))
                .map(|f| (f.file_name.clone(), f.name.clone()))
                .unwrap_or_default();
            let base_name = basename_win(&main_file).to_string();
            for i in 0..self.num_wagons {
                self.wagon_angles[i + 1] = world.rnd_f32() * PI;
                if let Some(wfid) = world.open_or_get_model(&base_name) {
                    let wp = Vec3::new(0.0, ((i + 1) * 5) as f32, 0.0) + self.base.pos;
                    self.wagon_pos.push(wp);
                    self.wagon_dirs.push(self.base.dir);
                    if let Some(wf) = world.frames.get_mut(&wfid) {
                        wf.pos = self.base.pos;
                        wf.set_dir(self.base.dir, 0.0);
                        wf.name = format!("{main_name}_vagon{i}");
                    }
                    world.update_frame(wfid);
                    world.set_frame_sector(wfid);
                    world.debustize_frame(wfid);
                    self.wagon_frames.push(Some(wfid));
                } else {
                    self.wagon_pos.push(Vec3::ZERO);
                    self.wagon_dirs.push(Vec3::UNIT_Z);
                    self.wagon_frames.push(None);
                }
            }
        }

        self.drive_speed = 0.0;
        self.safe_speed = self.max_speed;
        self.stop_time = 0;
        self.stopped = false;
        self.back_dist = (self.num_wagons + 1) as f32 * self.wagon_length + 30.0;
        self.base.dir.normalize();
        self.front_pos = self.base.pos + self.base.dir * (self.vehicle_length * 0.5);
        self.back_pos = self.base.pos - self.base.dir * (self.vehicle_length * 0.5);
        self.back_nodes.clear();
        self.forward_nodes.clear();
        self.found_next = true;

        self.sound = world.open_sound_file("nadzemka.wav");
        if let Some(sid) = self.sound {
            if let Some(f) = world.frames.get_mut(&sid) {
                f.pos = Vec3::ZERO;
                if let Some(snd) = f.sound.as_mut() {
                    snd.on = true;
                    snd.playing = true;
                    snd.volume = 0.0;
                    snd.out_vol = 0.0;
                    snd.looping = true;
                    snd.sound_type = I3DSOUND_POINT;
                    snd.cone_in = TAU;
                    snd.cone_out = TAU;
                    snd.range_near = 10.0;
                    snd.range_far = 65.0;
                    snd.range_mid = 1.0;
                    snd.range_mid_vol = 0.0;
                }
            }
            world.link_frame(sid, self.base.frame);
            world.update_frame(sid);
        }

        let mut coll = DynCollObject {
            coll_type: DYNCOLL_OBB,
            frame: self.base.frame,
            owner_actor: Some(self.base.actor_id),
            flags: DYNCOLLF_RAIL,
            ..DynCollObject::default()
        };
        if let Some(main_f) = self.base.frame.and_then(|fid| world.frames.get(&fid)) {
            let bvol = main_f.hr_bvol;
            let ext = main_f.world_scale;
            let mx = ext.x.max(ext.y.max(ext.z));
            let inv = main_f.world_matrix.inverted();
            self.coll_matrix = inv;
            coll.bbox = bvol.bbox;
            coll.bsphere = BSphere {
                pos: bvol.bsphere.pos.mul_mat4(&main_f.world_matrix),
                radius: mx * bvol.bsphere.radius,
            };
            coll.matrix = main_f.world_matrix;
            coll.inv_matrix = inv;
        }
        self.event_actor = None;
        self.blocker = None;
        self.coll_id = Some(world.dyn_insert(coll));
        self.deactivate_count = 2;

        // Collect all descendant frames whose suffix after the last '.' starts with "kolo".
        self.wheel_frames.clear();
        if let Some(main_fid) = self.base.frame {
            collect_wagon_wheels(main_fid, world, &mut self.wheel_frames, 0);
        }
        if let Some(&first_wheel) = self.wheel_frames.first() {
            if let Some(wf) = world.frames.get(&first_wheel) {
                let half_h = (wf.hr_bvol_w.bbox.max.y - wf.hr_bvol_w.bbox.min.y) * 0.5;
                if half_h.abs() > MRG_ZERO {
                    self.inv_wheel_radius = 1.0 / half_h;
                }
            }
        }
    }

    /// Faithful port of `C_wagon::AI` (`game/vehicles/C_wagon.cpp:458`, VA `0x004f3520`, RVA `0xf3520`).
    ///
    /// Handles blocker release/termination, 10 s station stops, rail-node advancement, braking
    /// curves, forward sphere collision sweep (cars, blocking wagons, pedestrians, world end),
    /// sound volume modulation, and spring positioning of the lead car and trailing carriages.
    pub fn ai(&mut self, time: u32, world: &mut RailWorld) {
        if let Some(blocker_id) = self.blocker {
            let b_state = world
                .actors
                .get(&blocker_id)
                .map_or(ACTSTATE_INACTIVE, |a| a.act_state);
            if b_state == ACTSTATE_ACTIVE {
                self.blocker = None;
                return;
            }
            if b_state == ACTSTATE_NONE {
                if let Some(ev_actor) = self.event_actor {
                    world.script_events.push((ev_actor, self.event_id));
                }
                self.base.set_act_state(ACTSTATE_NONE, world);
            }
            return;
        }

        if self.stopped {
            self.stop_time = self.stop_time.saturating_add(time);
            if self.stop_time > WAGON_STOP_TIME {
                self.stop_time = 0;
                self.stopped = false;
                self.drive_speed = 0.0;
                self.safe_speed = self.max_speed;
                if let Some(sid) = self.sound {
                    world.set_sound_volume(sid, 0.0);
                    world.set_sound_on(sid, true);
                }
            }
            for v in &mut self.pos_deltas {
                v.zero();
            }
            for v in &mut self.dir_deltas {
                v.zero();
            }
            return;
        }

        if !self.back_nodes.is_empty() {
            let b0 = self.back_nodes[0] as usize;
            let mut d = world
                .web_path
                .nodes
                .get(b0)
                .map_or(Vec3::ZERO, |n| n.pos - self.front_pos);
            if self.node_dir.is_null() {
                self.node_dir = d;
            }
            if d.angle_to(self.node_dir) >= FRAC_PI_2 || d.magnitude() < 0.1 {
                if world.web_path.is_stop_point(b0) {
                    self.safe_speed = 0.0;
                }
                if !self.forward_nodes.is_empty() {
                    let nxt = self.forward_nodes.remove(0);
                    self.back_nodes.insert(0, nxt);
                } else if let Some(node) = world.web_path.nodes.get(b0) {
                    for c in node.conns.iter().rev() {
                        if (c.flags & WEBF_ONEWAY) != 0 {
                            continue;
                        }
                        if self.back_nodes.len() >= 2
                            && self.back_nodes[self.back_nodes.len() - 2] == u32::from(c.node)
                        {
                            continue;
                        }
                        self.back_nodes.insert(0, u32::from(c.node));
                        break;
                    }
                }
                while self.back_nodes.len() > 2 {
                    let last_idx = self.back_nodes[self.back_nodes.len() - 1] as usize;
                    let prev_idx = self.back_nodes[self.back_nodes.len() - 2] as usize;
                    let d1 = world
                        .web_path
                        .nodes
                        .get(last_idx)
                        .map_or(0.0, |n| (self.front_pos - n.pos).magnitude());
                    if d1 <= self.back_dist {
                        break;
                    }
                    let d2 = world
                        .web_path
                        .nodes
                        .get(prev_idx)
                        .map_or(0.0, |n| (self.front_pos - n.pos).magnitude());
                    if d2 <= self.back_dist {
                        break;
                    }
                    self.back_nodes.pop();
                }
                if let Some(np) = world
                    .web_path
                    .nodes
                    .get(self.back_nodes[0] as usize)
                    .map(|n| n.pos)
                {
                    d = np - self.front_pos;
                    self.node_dir = d;
                }
            }

            let brake_dist = if self.acceleration.abs() > MRG_ZERO {
                (self.drive_speed * self.drive_speed) / (self.acceleration * 2.0)
            } else {
                0.0
            };
            if self.found_next {
                let first = self.back_nodes[0];
                self.create_forward_vector(first, brake_dist, world);
            }
            d.normalize();
            let step = time as f32 * self.drive_speed * 0.001;
            d *= step;
            self.collide(d, world);

            let d_after = world
                .web_path
                .nodes
                .get(self.back_nodes[0] as usize)
                .map_or(Vec3::ZERO, |n| n.pos - self.front_pos);
            let angle = d_after.angle_to(self.node_dir);
            if self.forward_nodes.is_empty() && (angle >= FRAC_PI_2 || d_after.magnitude() < 0.1) {
                if let Some(ev_actor) = self.event_actor {
                    world.script_events.push((ev_actor, self.event_id));
                }
                self.base.set_act_state(ACTSTATE_NONE, world);
            }

            let dv = time as f32 * self.acceleration * 0.001;
            if self.safe_speed > self.drive_speed {
                self.drive_speed += dv;
                if self.drive_speed > self.safe_speed {
                    self.drive_speed = self.safe_speed;
                }
            } else if self.safe_speed < self.drive_speed {
                self.drive_speed -= dv;
                if self.drive_speed < self.safe_speed {
                    self.drive_speed = self.safe_speed;
                }
            }

            if self.drive_speed == 0.0 && self.safe_speed == 0.0 {
                self.stop_time = 0;
                self.stopped = true;
                if let Some(sid) = self.sound {
                    world.set_sound_on(sid, false);
                }
            }
            if let Some(sid) = self.sound {
                if self.max_speed.abs() > MRG_ZERO {
                    world.set_sound_volume(sid, self.drive_speed / self.max_speed);
                }
            }

            let stop_dist = self.must_stop(world);
            if stop_dist > -1.0 && stop_dist <= brake_dist {
                self.safe_speed = stop_dist * self.acceleration * 2.0;
                if self.safe_speed >= 0.0 {
                    self.safe_speed = self.safe_speed.sqrt();
                }
            }

            let mut index = 1usize;
            self.back_pos =
                self.find_back_pos(self.front_pos, self.vehicle_length, &mut index, world);
            let old_pos = self.base.pos;
            let old_dir = self.base.dir;
            if let Some((npos, ndir)) =
                self.spring_process(time, 0, self.front_pos, self.back_pos, world)
            {
                self.base.pos = npos;
                self.base.dir = ndir;
            }
            if !self.pos_deltas.is_empty() {
                self.pos_deltas[0] = self.base.pos - old_pos;
                self.dir_deltas[0] = self.base.dir - old_dir;
            }

            let mut back = self.back_pos;
            for i in 0..self.num_wagons {
                let a = self.find_back_pos(
                    back,
                    self.wagon_length - self.vehicle_length,
                    &mut index,
                    world,
                );
                let b = self.find_back_pos(a, self.vehicle_length, &mut index, world);
                let prev_wp = self.wagon_pos.get(i).copied().unwrap_or(Vec3::ZERO);
                let prev_wd = self.wagon_dirs.get(i).copied().unwrap_or(Vec3::UNIT_Z);
                if let Some((npos, ndir)) = self.spring_process(time, i + 1, a, b, world) {
                    if let Some(slot) = self.wagon_pos.get_mut(i) {
                        *slot = npos;
                    }
                    if let Some(slot) = self.wagon_dirs.get_mut(i) {
                        *slot = ndir;
                    }
                }
                if let Some(slot) = self.pos_deltas.get_mut(i + 1) {
                    *slot = self.wagon_pos.get(i).copied().unwrap_or(Vec3::ZERO) - prev_wp;
                }
                if let Some(slot) = self.dir_deltas.get_mut(i + 1) {
                    *slot = self.wagon_dirs.get(i).copied().unwrap_or(Vec3::UNIT_Z) - prev_wd;
                }
                back = b;
            }
        } else {
            if let Some(near) =
                world
                    .web_path
                    .get_near_node(self.base.pos, -1.0, WEBF_RAIL | WEBF_STOP)
            {
                self.back_nodes.push(near as u32);
                let delta = world.web_path.nodes[near].pos - self.front_pos;
                self.front_pos += delta;
                self.back_pos += delta;
            }
            self.create_back_vector(self.front_pos, world);
        }
    }

    /// Faithful port of `C_wagon::Update` (`game/vehicles/C_wagon.cpp:641`, VA `0x004f48f0`, RVA `0xf48f0`).
    ///
    /// Skips while `stopped` or `blocker` is set; otherwise updates the lead frame, trailing
    /// carriages, OBB collision, `deactivate_count` countdown -> `ACTSTATE_INACTIVE`, and spins
    /// every `"kolo*"` wheel frame about `+X` by `-(time * drive_speed * 0.001 * inv_wheel_radius)`.
    pub fn update(&mut self, time: u32, world: &mut RailWorld) {
        if self.stopped || self.blocker.is_some() {
            return;
        }
        if let Some(fid) = self.base.frame {
            if let Some(f) = world.frames.get_mut(&fid) {
                f.pos = self.base.pos;
                f.set_dir(self.base.dir, 0.0);
            }
            world.set_frame_sector(fid);
            world.update_frame(fid);
        }
        for w in 0..self.num_wagons {
            if let Some(wfid) = self.wagon_frames.get(w).copied().flatten() {
                let wpos = self.wagon_pos.get(w).copied().unwrap_or(Vec3::ZERO);
                let wdir = self.wagon_dirs.get(w).copied().unwrap_or(Vec3::UNIT_Z);
                if let Some(wf) = world.frames.get_mut(&wfid) {
                    wf.pos = wpos;
                    wf.set_dir(wdir, 0.0);
                }
                world.set_frame_sector(wfid);
                world.update_frame(wfid);
            }
        }
        if let (Some(fid), Some(cid)) = (self.base.frame, self.coll_id) {
            if let Some(main_f) = world.frames.get(&fid) {
                let wm = main_f.world_matrix;
                let inv = wm.inverted();
                self.coll_matrix = inv;
                let bpos = main_f.hr_bvol.bsphere.pos.mul_mat4(&wm);
                world.dyn_update(cid, bpos, Some(wm), Some(inv));
            }
        }
        if self.deactivate_count > 0 {
            self.deactivate_count -= 1;
            if self.deactivate_count == 0 {
                self.forward_nodes.clear();
                self.base.set_act_state(ACTSTATE_INACTIVE, world);
            }
        }
        let mut f = time as f32 * self.drive_speed;
        f *= 0.001;
        f *= self.inv_wheel_radius;
        let mut q = Quat::IDENTITY;
        q.make(Vec3::UNIT_X, -f);
        for &wfid in self.wheel_frames.iter().rev() {
            if let Some(wf) = world.frames.get_mut(&wfid) {
                let mut rot = wf.rot;
                rot.multiply_zxy(q);
                wf.rot = rot;
            }
            world.update_frame(wfid);
        }
    }

    // ---- Internal wagon helpers ----

    fn create_back_vector(&mut self, pos: Vec3, world: &RailWorld) {
        if self.back_nodes.is_empty() {
            return;
        }
        let mut count = 0u32;
        while self.back_nodes.len() < WAGON_MAX_NODES {
            let Some(&last_u32) = self.back_nodes.last() else {
                break;
            };
            let Some(node) = world.web_path.nodes.get(last_u32 as usize) else {
                break;
            };
            let mut found = false;
            for c in node.conns.iter().rev() {
                if (c.flags & WEBF_ONEWAY) != 0 {
                    if self.back_nodes.len() >= 2
                        && self.back_nodes[self.back_nodes.len() - 2] == u32::from(c.node)
                    {
                        continue;
                    }
                    found = true;
                    self.back_nodes.push(u32::from(c.node));
                    break;
                }
            }
            if !found {
                return;
            }
            let Some(&new_last) = self.back_nodes.last() else {
                break;
            };
            let dist = world
                .web_path
                .nodes
                .get(new_last as usize)
                .map_or(0.0, |n| (n.pos - pos).magnitude());
            if dist > self.back_dist {
                count += 1;
            }
            if count > 2 {
                break;
            }
        }
    }

    fn create_forward_vector(&mut self, index: u32, dist: f32, world: &RailWorld) {
        let mut total = 0.0_f32;
        let n = self.forward_nodes.len();
        if n > 0 {
            if let Some(mut prev) = world
                .web_path
                .nodes
                .get(self.forward_nodes[0] as usize)
                .map(|nd| nd.pos)
            {
                for &idx in self.forward_nodes.iter().skip(1) {
                    if let Some(cur) = world.web_path.nodes.get(idx as usize).map(|nd| nd.pos) {
                        total += (prev - cur).magnitude();
                        prev = cur;
                    }
                }
            }
        }
        if total > dist {
            return;
        }
        let mut cur_idx = if n > 0 {
            self.forward_nodes[n - 1] as usize
        } else {
            index as usize
        };
        while self.forward_nodes.len() < WAGON_MAX_NODES && total <= dist {
            let Some(node) = world.web_path.nodes.get(cur_idx) else {
                break;
            };
            let prev = node.pos;
            self.found_next = false;
            let mut next_opt = None;
            for c in node.conns.iter().rev() {
                if (c.flags & WEBF_ONEWAY) == 0 {
                    if self.forward_nodes.len() >= 2
                        && self.forward_nodes[self.forward_nodes.len() - 2] == u32::from(c.node)
                    {
                        continue;
                    }
                    self.found_next = true;
                    next_opt = Some(c.node as usize);
                    break;
                }
            }
            let Some(next_idx) = next_opt else {
                break;
            };
            self.forward_nodes.push(next_idx as u32);
            cur_idx = next_idx;
            if let Some(next_node) = world.web_path.nodes.get(cur_idx) {
                total += (prev - next_node.pos).magnitude();
            } else {
                break;
            }
        }
    }

    fn must_stop(&self, world: &RailWorld) -> f32 {
        let Some(&b0) = self.back_nodes.first() else {
            return -1.0;
        };
        let Some(node0) = world.web_path.nodes.get(b0 as usize) else {
            return -1.0;
        };
        let mut dist = (self.front_pos - node0.pos).magnitude();
        let mut prev = node0.pos;
        if world.web_path.is_stop_point(b0 as usize) {
            return dist;
        }
        for &fn_idx in &self.forward_nodes {
            if let Some(nd) = world.web_path.nodes.get(fn_idx as usize) {
                dist += (prev - nd.pos).magnitude();
                if world.web_path.is_stop_point(fn_idx as usize) {
                    return dist;
                }
                prev = nd.pos;
            }
        }
        -1.0
    }

    fn find_back_pos(&self, pos: Vec3, dist: f32, index: &mut usize, world: &RailWorld) -> Vec3 {
        let size = self.back_nodes.len();
        if size == 0 {
            return pos;
        }
        let mut i = (*index).min(size - 1);
        let mut d = Vec3::ZERO;
        while i < size {
            let npos = world
                .web_path
                .nodes
                .get(self.back_nodes[i] as usize)
                .map_or(pos, |n| n.pos);
            d = npos - pos;
            if d.magnitude() > dist + 0.001 {
                break;
            }
            i += 1;
        }
        if i >= size {
            i = size - 1;
        }
        if i == *index {
            d.normalize();
            pos + d * dist
        } else {
            let p_prev = world
                .web_path
                .nodes
                .get(self.back_nodes[i - 1] as usize)
                .map_or(pos, |n| n.pos);
            let p_cur = world
                .web_path
                .nodes
                .get(self.back_nodes[i] as usize)
                .map_or(pos, |n| n.pos);
            let len_a = (p_prev - pos).magnitude();
            let len_b = (p_cur - pos).magnitude();
            let delta = len_b - len_a;
            if delta < MRG_ZERO {
                p_cur
            } else {
                let scale = (dist - len_a) / delta;
                *index = i;
                p_prev + (p_cur - p_prev) * scale
            }
        }
    }

    fn spring_process(
        &mut self,
        time: u32,
        index: usize,
        front: Vec3,
        back: Vec3,
        world: &RailWorld,
    ) -> Option<(Vec3, Vec3)> {
        if self.drive_speed < MRG_ZERO || self.max_speed.abs() < MRG_ZERO {
            return None;
        }
        let fid_opt = if index == 0 {
            self.base.frame
        } else {
            self.wagon_frames.get(index - 1).copied().flatten()
        };
        let m = fid_opt
            .and_then(|fid| world.frames.get(&fid))
            .map_or(Mat4::IDENTITY, |f| f.world_matrix);
        let k = self.drive_speed / self.max_speed;
        if let Some(ang) = self.wagon_angles.get_mut(index) {
            *ang += (time as f32) / (1000.0 / (12.0 * k));
            if *ang > TAU {
                *ang -= TAU;
            }
            let v = Vec3::UNIT_X.rotate_by_mat4(&m);
            let s = (*ang + FRAC_PI_2).sin();
            let f2 = front + v * (s * 0.01 * k);
            let b2 = back - v * (s * 0.01 * k);
            let mut dir = f2 - b2;
            let out = b2 + dir * 0.5;
            dir.normalize();
            Some((out, dir))
        } else {
            None
        }
    }

    fn collide(&mut self, d: Vec3, world: &mut RailWorld) {
        let from = d.normalized() * ((self.wagon_length - self.vehicle_length) * 0.5)
            + self.front_pos;
        let hit_opt = world.sphere_sweep_hit;
        self.front_pos += d;
        let Some(hit) = hit_opt else {
            return;
        };
        if (hit.flags & COLLHF_DYNAMIC) == 0 {
            return;
        }
        let hitpos = hit.hit_pos + hit.normal * -1.5;
        let mut normal = hit.normal;
        let Some(owner_id) = hit.owner_actor else {
            if let Some(ev_actor) = self.event_actor {
                world.script_events.push((ev_actor, self.event_id));
            }
            self.base.set_act_state(ACTSTATE_NONE, world);
            return;
        };
        let (owner_type, owner_state, owner_frame) = world
            .actors
            .get(&owner_id)
            .map_or((0, ACTSTATE_ACTIVE, None), |a| {
                (a.actor_type, a.act_state, a.frame)
            });
        match owner_type {
            ACTOR_CAR => {
                normal.y = 0.0;
                normal.normalize();
                let vel = d * self.drive_speed;
                if let Some(car) = world.actors.get_mut(&owner_id) {
                    car.car_static_impulses.push(RecordedCarImpulse {
                        hit_pos: hitpos,
                        normal,
                        vel,
                    });
                }
            }
            ACTOR_WAGON => {
                if owner_state == ACTSTATE_NONE {
                    if let Some(ev_actor) = self.event_actor {
                        world.script_events.push((ev_actor, self.event_id));
                    }
                    self.base.set_act_state(ACTSTATE_NONE, world);
                } else {
                    self.front_pos += hitpos - from;
                    self.drive_speed = 0.0;
                    self.blocker = Some(owner_id);
                }
            }
            _ => {
                if let Some(ofid) = owner_frame {
                    let wp = world
                        .frames
                        .get(&ofid)
                        .map_or(Vec3::ZERO, SimFrame::world_pos);
                    let side = Vec2::new(wp.x, wp.z).distance_to_line(
                        Vec2::new(self.front_pos.x, self.front_pos.z),
                        Vec2::new(d.x, d.z),
                    );
                    let mut perp = if side < 0.0 {
                        Vec3::new(d.z, d.y, -d.x)
                    } else {
                        Vec3::new(-d.z, d.y, d.x)
                    };
                    perp.normalize();
                    perp *= 5.0;
                    if let Some(act) = world.actors.get_mut(&owner_id) {
                        act.received_collisions.push(RecordedActorCollision {
                            caller: self.base.actor_id,
                            hit_pos: hitpos,
                            vel: perp,
                            normal,
                            mass: 40000.0,
                            frame: self.base.frame,
                        });
                    }
                }
            }
        }
    }
}

/// Faithful recursive wheel collector (`C_wagon::GameInit::S_hlp::cbEnumFrame`, `C_wagon.cpp:809`).
fn collect_wagon_wheels(
    fid: FrameId,
    world: &RailWorld,
    out: &mut Vec<FrameId>,
    depth: usize,
) {
    if depth >= MAX_WALK_STEPS {
        return;
    }
    let Some(frm) = world.frames.get(&fid) else {
        return;
    };
    let tail = match frm.name.rfind('.') {
        Some(dot) => &frm.name[dot + 1..],
        None => frm.name.as_str(),
    };
    if tail.len() >= 4 && tail[..4].eq_ignore_ascii_case("kolo") {
        out.push(fid);
    }
    let children = frm.children.clone();
    for cid in children.into_iter().rev() {
        collect_wagon_wheels(cid, world, out, depth + 1);
    }
}

// ============================================================================
// `C_rail_generator` Core Port (1 missing VC6 function)
// ============================================================================

/// Behavioral parity state for `C_rail_generator` (`game/vehicles/C_rail_generator.h`, `.cpp`).
#[derive(Debug, Clone)]
pub struct RailGeneratorCore {
    pub base: ActorBase,
    pub num_vehicles: u32,
    pub ai_period: u32,
    pub range: f32,
    pub unknown_7c: i32,
    pub ai_timer: u32,
}

impl RailGeneratorCore {
    /// Matches `C_rail_generator::C_rail_generator()` (`game/vehicles/C_rail_generator.cpp:36`).
    pub fn new(actor_id: ActorId) -> Self {
        Self {
            base: ActorBase::new(actor_id, ACTOR_RAIL_GENERATOR),
            num_vehicles: 1,
            ai_period: 5000,
            range: 130.0,
            unknown_7c: 1,
            ai_timer: 0,
        }
    }

    /// Faithful port of `C_rail_generator::SaveData` (`game/vehicles/C_rail_generator.cpp:65`, VA `0x005966a0`, RVA `0x1966a0`).
    ///
    /// Writes the exact 9-byte mission chunk: `version: u8 = 0`, `num_vehicles: u32`, `ai_period: u32`.
    pub fn save_data(&self, out: &mut Vec<u8>) -> bool {
        let version: u8 = 0;
        out.push(version);
        out.extend_from_slice(&self.num_vehicles.to_le_bytes());
        out.extend_from_slice(&self.ai_period.to_le_bytes());
        true
    }

    /// Companion loader matching `C_rail_generator::LoadData` (`game/vehicles/C_rail_generator.cpp:74`).
    pub fn load_data(&mut self, buf: &[u8], off: &mut usize) -> bool {
        let Some(_version) = read_u8(buf, off) else {
            return false;
        };
        let Some(num_vehicles) = read_u32_le(buf, off) else {
            return false;
        };
        let Some(ai_period) = read_u32_le(buf, off) else {
            return false;
        };
        self.num_vehicles = num_vehicles;
        self.ai_period = ai_period;
        true
    }
}

// ============================================================================
// Unit Tests (covering all 30 ported functions across all 4 VC6 files)
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;

    fn approx(a: f32, b: f32, eps: f32) -> bool {
        (a - b).abs() <= eps
    }

    /// Builds a 4-node closed rectangular rail loop (nodes 0 -> 1 -> 2 -> 3 -> 0)
    /// with forward open edges and reverse `WEBF_ONEWAY` edges, node 2 marked `WEBF_STOP`.
    fn build_rail_loop(world: &mut RailWorld) {
        let coords = [
            Vec3::new(0.0, 0.0, 0.0),
            Vec3::new(0.0, 0.0, 30.0),
            Vec3::new(30.0, 0.0, 30.0),
            Vec3::new(30.0, 0.0, 0.0),
        ];
        world.web_path.nodes.clear();
        for (i, &p) in coords.iter().enumerate() {
            let next = ((i + 1) % 4) as u16;
            let prev = ((i + 3) % 4) as u16;
            let flags = if i == 2 {
                WEBF_RAIL | WEBF_STOP
            } else {
                WEBF_RAIL
            };
            world.web_path.nodes.push(WebNode {
                pos: p,
                flags,
                id: (100 + i) as u16,
                conns: vec![
                    WebConn {
                        node: next,
                        flags: WEBF_RAIL,
                        distance: 30.0,
                    },
                    WebConn {
                        node: prev,
                        flags: WEBF_RAIL | WEBF_ONEWAY,
                        distance: 30.0,
                    },
                ],
            });
        }
    }

    fn build_tram_model(world: &mut RailWorld, file_name: &str) -> FrameId {
        let root = world.create_frame(FRAME_MODEL, "Tram01");
        if let Some(f) = world.frames.get_mut(&root) {
            f.file_name = file_name.to_string();
            f.pos = Vec3::new(0.0, 0.0, 2.0);
            f.set_dir(Vec3::UNIT_Z, 0.0);
            f.recompute_matrices();
        }
        let target_e = world.create_frame(FRAME_TARGET, "targetE");
        let target_n = world.create_frame(FRAME_TARGET, "targetN");
        world.add_child(root, target_e);
        world.add_child(root, target_n);

        // Seat row 0: S -> E along Z
        let row_s = world.create_frame(FRAME_DUMMY, "row0_s");
        if let Some(f) = world.frames.get_mut(&row_s) {
            f.property = "RAIL_ROW0_S".to_string();
            f.pos = Vec3::new(-0.8, 0.5, -2.0);
        }
        let row_e = world.create_frame(FRAME_DUMMY, "row0_e");
        if let Some(f) = world.frames.get_mut(&row_e) {
            f.property = "RAIL_ROW0_E".to_string();
            f.pos = Vec3::new(-0.8, 0.5, 2.0);
        }
        world.add_child(root, row_s);
        world.add_child(root, row_e);

        // Entry 0: E (inner) + S (outer)
        let ent_e = world.create_frame(FRAME_DUMMY, "ent0_e");
        if let Some(f) = world.frames.get_mut(&ent_e) {
            f.property = "RAIL_ENTRY0_E".to_string();
            f.pos = Vec3::new(0.5, 0.0, 0.0);
        }
        let ent_s = world.create_frame(FRAME_DUMMY, "ent0_s");
        if let Some(f) = world.frames.get_mut(&ent_s) {
            f.property = "RAIL_ENTRY0_S".to_string();
            f.pos = Vec3::new(2.0, 0.0, 0.0);
        }
        world.add_child(root, ent_e);
        world.add_child(root, ent_s);

        // Door leaves
        let door_r = world.create_frame(FRAME_DUMMY, "Tram.doorR");
        if let Some(f) = world.frames.get_mut(&door_r) {
            f.property = "RAIL_DOOR0_R".to_string();
        }
        let door_l = world.create_frame(FRAME_DUMMY, "Tram.doorL");
        if let Some(f) = world.frames.get_mut(&door_l) {
            f.property = "RAIL_DOOR0_L".to_string();
        }
        world.add_child(root, door_r);
        world.add_child(root, door_l);

        // Breakable window
        let win = world.create_frame(FRAME_VISUAL, "win0");
        if let Some(f) = world.frames.get_mut(&win) {
            f.property = "[DEFORM GLASS]".to_string();
            f.pos = Vec3::new(1.0, 1.5, 0.0);
        }
        world.add_child(root, win);

        // Driver dummy
        let ridic = world.create_frame(FRAME_DUMMY, "ridic");
        if let Some(f) = world.frames.get_mut(&ridic) {
            f.pos = Vec3::new(0.0, 0.5, 3.0);
        }
        world.add_child(root, ridic);

        // Lights
        let l_on = world.create_frame(FRAME_DUMMY, "light_on");
        if let Some(f) = world.frames.get_mut(&l_on) {
            f.property = "RAIL_LIGHT_ON".to_string();
        }
        let l_off = world.create_frame(FRAME_DUMMY, "light_off");
        if let Some(f) = world.frames.get_mut(&l_off) {
            f.property = "RAIL_LIGHT_OFF".to_string();
        }
        let proj = world.create_frame(FRAME_DUMMY, "light_proj");
        if let Some(f) = world.frames.get_mut(&proj) {
            f.property = "RAIL_PROJECTOR".to_string();
            f.pos = Vec3::new(0.0, 1.0, 4.0);
        }
        world.add_child(root, l_on);
        world.add_child(root, l_off);
        world.add_child(root, proj);

        root
    }

    // ---- Railway tests (15 functions) ----

    #[test]
    fn railway_init_accepts_only_model_frames() {
        let mut world = RailWorld::default();
        let dummy = world.create_frame(FRAME_DUMMY, "not_model");
        let model = build_tram_model(&mut world, "models\\salina.i3d");
        let mut rlw = RailwayCore::new(10);

        assert!(!rlw.init(None, &mut world));
        assert!(!rlw.init(Some(dummy), &mut world));
        assert!(rlw.init(Some(model), &mut world));
        assert_eq!(rlw.base.frame, Some(model));
        assert_eq!(rlw.base.number, 1);
        assert_eq!(rlw.base.act_state, ACTSTATE_ACTIVE);
        let te = world.find_child_frame(model, "targetE", ENUMF_TARGET);
        let tn = world.find_child_frame(model, "targetN", ENUMF_TARGET);
        assert_eq!(te.and_then(|id| world.frames.get(&id)).map(|f| f.on), Some(false));
        assert_eq!(tn.and_then(|id| world.frames.get(&id)).map(|f| f.on), Some(false));
    }

    #[test]
    fn railway_enum_callbacks_parse_all_dummy_kinds() {
        let mut dummies = Vec::new();
        let mut f_coll = SimFrame::new(1, FRAME_DUMMY, "c");
        f_coll.property = "RAIL_COLL".to_string();
        assert_eq!(cb_enum_dummies(&f_coll, &mut dummies), I3DENUMRET_OK);

        let mut f_glass = SimFrame::new(2, FRAME_VISUAL, "g");
        f_glass.property = "[DEFORM GLASS]".to_string();
        assert_eq!(cb_enum_dummies(&f_glass, &mut dummies), I3DENUMRET_OK);

        let mut f_ent_s = SimFrame::new(3, FRAME_DUMMY, "es");
        f_ent_s.property = "RAIL_ENTRY12_S".to_string();
        assert_eq!(cb_enum_dummies(&f_ent_s, &mut dummies), I3DENUMRET_OK);

        let mut f_ent_e = SimFrame::new(4, FRAME_DUMMY, "ee");
        f_ent_e.property = "RAIL_ENTRY12_E".to_string();
        assert_eq!(cb_enum_dummies(&f_ent_e, &mut dummies), I3DENUMRET_OK);

        let mut f_row_s = SimFrame::new(5, FRAME_DUMMY, "rs");
        f_row_s.property = "RAIL_ROW7_S".to_string();
        assert_eq!(cb_enum_dummies(&f_row_s, &mut dummies), I3DENUMRET_OK);

        let mut f_row_e = SimFrame::new(6, FRAME_DUMMY, "re");
        f_row_e.property = "RAIL_ROW7_E".to_string();
        assert_eq!(cb_enum_dummies(&f_row_e, &mut dummies), I3DENUMRET_OK);

        let mut f_door_r = SimFrame::new(7, FRAME_DUMMY, "dr");
        f_door_r.property = "RAIL_DOOR3_R".to_string();
        assert_eq!(cb_enum_dummies(&f_door_r, &mut dummies), I3DENUMRET_OK);

        let mut f_door_l = SimFrame::new(8, FRAME_DUMMY, "dl");
        f_door_l.property = "RAIL_DOOR3_L".to_string();
        assert_eq!(cb_enum_dummies(&f_door_l, &mut dummies), I3DENUMRET_OK);

        let mut f_bad = SimFrame::new(9, FRAME_DUMMY, "bad");
        f_bad.property = "RAIL_DOOR3_X".to_string();
        assert_eq!(cb_enum_dummies(&f_bad, &mut dummies), I3DENUMRET_OK);

        assert_eq!(dummies.len(), 8);
        assert_eq!(dummies[0], RailDummy { dummy_type: RDUMMY_COLL, num: 0, side: 0, frame: 1 });
        assert_eq!(dummies[1], RailDummy { dummy_type: RDUMMY_GLASS, num: 0, side: 0, frame: 2 });
        assert_eq!(dummies[2], RailDummy { dummy_type: RDUMMY_ENTRY, num: 12, side: 0, frame: 3 });
        assert_eq!(dummies[3], RailDummy { dummy_type: RDUMMY_ENTRY, num: 12, side: 1, frame: 4 });
        assert_eq!(dummies[4], RailDummy { dummy_type: RDUMMY_ROW, num: 7, side: 0, frame: 5 });
        assert_eq!(dummies[5], RailDummy { dummy_type: RDUMMY_ROW, num: 7, side: 1, frame: 6 });
        assert_eq!(dummies[6], RailDummy { dummy_type: RDUMMY_DOOR, num: 3, side: 0, frame: 7 });
        assert_eq!(dummies[7], RailDummy { dummy_type: RDUMMY_DOOR, num: 3, side: 1, frame: 8 });

        // cbEnumDummiesVagons
        let mut wagon_dummies = Vec::new();
        assert_eq!(cb_enum_dummies_vagons(&f_coll, &mut wagon_dummies), I3DENUMRET_OK);
        assert_eq!(cb_enum_dummies_vagons(&f_glass, &mut wagon_dummies), I3DENUMRET_OK);
        assert_eq!(wagon_dummies.len(), 1);
        assert_eq!(wagon_dummies[0].dummy_type, RDUMMY_GLASS);
        assert_eq!(wagon_dummies[0].frame, 2);

        // cbEnumDestroy
        assert!(!f_coll.released);
        assert_eq!(cb_enum_destroy(&mut f_coll), I3DENUMRET_OK);
        assert!(f_coll.released);
    }

    #[test]
    fn railway_game_init_and_game_done_full_lifecycle() {
        let mut world = RailWorld {
            night_mission: true,
            game_effects: OPTION_HIGH,
            ..RailWorld::default()
        };
        build_rail_loop(&mut world);

        // Add a semaphore crossing near rail node 1 (0, 0, 30) aligned along +Z.
        world.roads.nodes.push(RoadNode {
            pos: Vec3::new(0.0, 0.0, 29.0),
        });
        world.roads.crossings.push(RoadCrossing {
            pos: Vec3::new(0.0, 0.0, 35.0),
            semaphore: true,
            conns: [0, NEARNODE_NONE, NEARNODE_NONE, NEARNODE_NONE],
        });

        // Add a nearby pedestrian traffic generator.
        let mut gen = WorldActorInfo::new(50, ACTOR_TRAFFIC_GENERATOR);
        gen.pos = Vec3::new(10.0, 0.0, 10.0);
        gen.traffic_models = vec!["civ01.i3d".to_string()];
        world.actors.insert(50, gen);

        let model = build_tram_model(&mut world, "models\\salina.i3d");
        let mut rlw = RailwayCore::new(10);
        rlw.num_wagons = 1;
        assert!(rlw.init(Some(model), &mut world));
        rlw.game_init(&mut world);

        assert!(!rlw.metro);
        assert_eq!(rlw.sound_ids, [0x9e, 0xa0, 0xa1]);
        assert_eq!(rlw.wagon_frames.len(), 1);
        assert!(rlw.wagon_frames[0].is_some());
        assert_eq!(rlw.colls.len(), 2);
        assert_eq!(world.radar_objects.len(), 2);
        assert!(rlw.inv_inertia > 0.0);
        assert!(!rlw.lights.is_empty());
        assert!(rlw.persons.iter().any(|p| p.is_driver && p.state == RH_DRIVER));
        assert!(rlw.persons.len() > 1);
        assert!(world.rain_dummy.is_some());
        assert_eq!(world.semaphores.len(), 1);
        assert_eq!(world.semaphores[0].web_node_index, 1);
        assert_ne!(world.web_path.nodes[1].flags & WEBF_SEMAPHORE, 0);
        assert_eq!(world.rlws, vec![10]);

        rlw.game_done(&mut world);
        assert!(rlw.back_nodes.is_empty());
        assert!(rlw.wagon_frames.is_empty());
        assert!(rlw.colls.is_empty());
        assert!(rlw.lights.is_empty());
        assert!(rlw.persons.is_empty());
        assert!(world.radar_objects.is_empty());
        assert!(world.semaphores.is_empty());
        assert!(world.rlws.is_empty());
        assert!(world.rain_dummy.is_none());
        assert_eq!(world.stored_sounds.len(), 3);
    }

    #[test]
    fn railway_ai_station_cycle_signal_obstacle_and_visibility() {
        let mut world = RailWorld::default();
        build_rail_loop(&mut world);
        let model = build_tram_model(&mut world, "models\\metro.i3d");
        let mut player = WorldActorInfo::new(1, ACTOR_PLAYER);
        player.pos = Vec3::new(0.0, 0.0, 0.0);
        world.actors.insert(1, player);
        world.player_actor = Some(1);

        let mut rlw = RailwayCore::new(10);
        rlw.num_wagons = 0;
        assert!(rlw.init(Some(model), &mut world));
        rlw.game_init(&mut world);
        assert!(rlw.metro);
        assert_eq!(rlw.sound_ids, [0x9d, 0x123, 0xa1]);

        // salina_v_kine suppresses AI completely.
        world.salina_v_kine = true;
        let prev_time = rlw.state_time;
        rlw.ai(500, &mut world);
        assert_eq!(rlw.state_time, prev_time);
        world.salina_v_kine = false;

        // Station stop state machine: STOPPED -> LEAVING -> ENTERING -> DOORS_OPEN -> SCHEDULE -> DEPART -> DRIVE.
        rlw.persons.clear();
        rlw.rlw_state = RLW_STOPPED;
        rlw.ai(100, &mut world);
        assert_eq!(rlw.rlw_state, RLW_LEAVING);
        rlw.ai(100, &mut world);
        assert_eq!(rlw.rlw_state, RLW_ENTERING);
        rlw.ai(100, &mut world);
        assert_eq!(rlw.rlw_state, RLW_DOORS_OPEN);
        rlw.state_time = 10001;
        rlw.ai(100, &mut world);
        assert_eq!(rlw.rlw_state, RLW_SCHEDULE);
        rlw.ai(100, &mut world);
        assert_eq!(rlw.rlw_state, RLW_DEPART);
        rlw.ai(100, &mut world);
        assert_eq!(rlw.rlw_state, RLW_DRIVE);

        // Signal slow resumes on GREEN semaphore.
        rlw.rlw_state = RLW_SIGNAL_SLOW;
        rlw.drive_speed = 2.0;
        rlw.semaphore_axis_x = Some(false);
        world.semaphore_phase_z = 5; // GREEN
        rlw.ai(100, &mut world);
        assert_eq!(rlw.rlw_state, RLW_DRIVE);

        // Obstacle decelerates and clears after >5000ms.
        rlw.metro = false;
        rlw.rlw_state = RLW_OBSTACLE;
        rlw.drive_speed = 0.0;
        rlw.state_time = 5000;
        rlw.ai(100, &mut world);
        assert_eq!(rlw.rlw_state, RLW_DRIVE);

        // No-driver coasts down.
        rlw.rlw_state = RLW_NO_DRIVER;
        rlw.drive_speed = 3.0;
        rlw.ai(500, &mut world);
        assert!(approx(rlw.drive_speed, 1.5, 1e-4));

        // Distance hysteresis: move camera 600 m away -> SHOWN -> TO_HIDE -> HIDDEN.
        world.camera_pos = Vec3::new(600.0, 0.0, 0.0);
        rlw.ai(50, &mut world);
        assert_eq!(rlw.visibility, RAILVIS_TO_HIDE);
        rlw.ai(50, &mut world);
        assert_eq!(rlw.visibility, RAILVIS_HIDDEN);
        // Move camera back -> TO_SHOW -> SHOWN.
        world.camera_pos = rlw.front_pos;
        rlw.ai(50, &mut world);
        assert_eq!(rlw.visibility, RAILVIS_TO_SHOW);
        rlw.ai(50, &mut world);
        assert_eq!(rlw.visibility, RAILVIS_SHOWN);
    }

    #[test]
    fn railway_update_hides_revives_dead_driver_and_follows_ahead() {
        let mut world = RailWorld::default();
        build_rail_loop(&mut world);
        let model = build_tram_model(&mut world, "models\\salina.i3d");
        let mut rlw = RailwayCore::new(10);
        rlw.num_wagons = 0;
        assert!(rlw.init(Some(model), &mut world));
        rlw.game_init(&mut world);

        // Mark driver dead and put tram in RLW_NO_DRIVER, then trigger RAILVIS_TO_HIDE.
        for p in &mut rlw.persons {
            if p.is_driver {
                p.state = RH_DRIVER_DEAD;
            }
        }
        rlw.saved_rlw_state = RLW_DRIVE;
        rlw.rlw_state = RLW_NO_DRIVER;
        rlw.lock_count = 2;
        rlw.visibility = RAILVIS_TO_HIDE;
        rlw.update(16, &mut world);

        assert_eq!(rlw.rlw_state, RLW_DRIVE);
        assert_eq!(rlw.lock_count, 0);
        assert!(rlw.persons.iter().any(|p| p.is_driver && p.state == RH_DRIVER));
        assert!(world.radar_objects.is_empty());

        // Trigger RAILVIS_TO_SHOW to re-activate radar and collisions.
        rlw.visibility = RAILVIS_TO_SHOW;
        rlw.update(16, &mut world);
        assert_eq!(world.radar_objects.len(), 1);

        // Place another railway vehicle 20 m ahead -> StopBehindVehicleAhead switches to RLW_FOLLOW.
        rlw.ahead = Some(20);
        world.rail_snapshots.insert(
            20,
            RailAheadSnapshot {
                first_back_node: Some(1),
                frame_pos: rlw.base.pos + Vec3::new(0.0, 0.0, 20.0),
                last_wagon_pos: rlw.base.pos + Vec3::new(0.0, 0.0, 20.0),
            },
        );
        rlw.visibility = RAILVIS_SHOWN;
        rlw.update(16, &mut world);
        assert_eq!(rlw.rlw_state, RLW_FOLLOW);
        assert_eq!(rlw.saved_rlw_state, RLW_DRIVE);
    }

    #[test]
    fn railway_collision_and_hit_handle_glass_passengers_and_driver() {
        let mut world = RailWorld::default();
        build_rail_loop(&mut world);
        let model = build_tram_model(&mut world, "models\\salina.i3d");
        let mut car = WorldActorInfo::new(2, ACTOR_CAR);
        car.pos = Vec3::new(2.0, 0.0, 2.0);
        world.actors.insert(2, car);
        let don = WorldActorInfo::new(3, ACTOR_DON_OCAS);
        world.actors.insert(3, don);
        world.don_ocas_actor = Some(3);

        let mut rlw = RailwayCore::new(10);
        rlw.num_wagons = 0;
        assert!(rlw.init(Some(model), &mut world));
        rlw.game_init(&mut world);

        // High-speed car collision near window (1.0, 1.5, 0.0) cracks it.
        let win_world = Vec3::new(1.0, 1.5, 0.0)
            .mul_mat4(&world.frames.get(&model).map_or(Mat4::IDENTITY, |f| f.world_matrix));
        let res = rlw.collision(
            &CollisionEvent {
                other_actor: 2,
                hit_pos: win_world,
                vel: Vec3::new(5.0, 0.0, 0.0),
                normal: Vec3::UNIT_X,
                mass: 1200.0,
                frame: Some(model),
            },
            &mut world,
        );
        assert!(!res);
        assert!(rlw.collided);
        assert_eq!(rlw.glass.windows[0].state, RWINDOW_CRACKED);

        // HIT_EXPLOSION > 280 kills passengers and shatters the cracked window.
        let expl_ok = rlw.hit(
            &HitEvent {
                hit_type: HIT_EXPLOSION,
                v1: Vec3::UNIT_Z,
                v2: Vec3::ZERO,
                v3: Vec3::UNIT_Y,
                damage: 300.0,
                attacker: None,
                part: HIT_PART_BODY,
                frame: Some(model),
            },
            &mut world,
        );
        assert!(expl_ok);
        assert_eq!(rlw.glass.windows[0].state, RWINDOW_BROKEN);
        assert!(!world.broken_glass_events.is_empty());

        // HIT_SHOT hitting the driver transitions to RLW_NO_DRIVER and sets MAT_PASSENGER.
        let driver_fid = rlw.driver.frame_model;
        if let Some(dfid) = driver_fid {
            world.col_hierarchy_hits = vec![dfid];
            let shot_ok = rlw.hit(
                &HitEvent {
                    hit_type: HIT_SHOT,
                    v1: Vec3::UNIT_Z,
                    v2: Vec3::ZERO,
                    v3: Vec3::UNIT_Y,
                    damage: 50.0,
                    attacker: None,
                    part: HIT_PART_BODY,
                    frame: Some(model),
                },
                &mut world,
            );
            assert!(shot_ok);
            assert_eq!(rlw.material, MAT_PASSENGER);
            assert_eq!(rlw.rlw_state, RLW_NO_DRIVER);
        }

        // HIT_SHOT hitting main railway frame sets MAT_METAL_STRUCTURE.
        world.col_hierarchy_hits = vec![model];
        let metal_ok = rlw.hit(
            &HitEvent {
                hit_type: HIT_SHOT,
                v1: Vec3::UNIT_Z,
                v2: Vec3::ZERO,
                v3: Vec3::UNIT_Y,
                damage: 20.0,
                attacker: None,
                part: HIT_PART_BODY,
                frame: Some(model),
            },
            &mut world,
        );
        assert!(metal_ok);
        assert_eq!(rlw.material, MAT_METAL_STRUCTURE);
    }

    #[test]
    fn railway_is_possible_coll_bound_points_speed_and_save_load() {
        let mut world = RailWorld::default();
        build_rail_loop(&mut world);
        let model = build_tram_model(&mut world, "models\\salina.i3d");

        let mut rlw = RailwayCore::new(10);
        rlw.num_wagons = 1;
        assert!(rlw.init(Some(model), &mut world));
        rlw.game_init(&mut world);

        // IsPossibleColl: stopped tram returns immediate whole-sphere hit.
        rlw.rlw_state = RLW_STOPPED;
        rlw.drive_speed = 0.0;
        let hit = rlw.is_possible_coll(&PossibleCollQuery {
            actor_id: 99,
            act_pos: rlw.base.pos + Vec3::new(0.0, 0.0, 1.0),
            act_move: Vec3::new(0.0, 0.0, -5.0),
            radius: 1.0,
        });
        assert!(hit.is_some());
        assert_eq!(hit.map(|h| h.coll_actor), Some(10));

        // Miss far away.
        let miss = rlw.is_possible_coll(&PossibleCollQuery {
            actor_id: 99,
            act_pos: Vec3::new(500.0, 0.0, 500.0),
            act_move: Vec3::UNIT_X,
            radius: 1.0,
        });
        assert!(miss.is_none());

        // GetActorSpeed.
        rlw.drive_speed = 8.5;
        let spd = rlw.get_actor_speed(&world);
        assert!(approx(spd.magnitude(), 8.5, 1e-4));

        // GetBoundPoints2D: 4 + 4 * num_wagons = 8 points.
        let mut pts = Vec::new();
        assert!(rlw.get_bound_points_2d(&mut pts, None, &world));
        assert_eq!(pts.len(), 8);

        // SaveGameSave + SaveGameLoad exact 13 + 80 = 93 bytes round-trip.
        rlw.rlw_state = RLW_SIGNAL_SLOW;
        rlw.visibility = RAILVIS_TO_HIDE;
        rlw.state_time = 4321;
        rlw.drive_speed = 6.25;
        let mut bytes = Vec::new();
        assert!(rlw.save_game_save(&mut bytes, &world));
        assert_eq!(bytes.len(), ACTOR_SAVEGAME_SIZE + RAILWAY_SAVEGAME_PAYLOAD_SIZE);

        let mut loaded = RailwayCore::new(10);
        loaded.num_wagons = 1;
        assert!(loaded.init(Some(model), &mut world));
        loaded.visibility = RAILVIS_SHOWN;
        let mut off = 0usize;
        assert!(loaded.save_game_load(&bytes, &mut off, &mut world));
        assert_eq!(off, bytes.len());
        assert_eq!(loaded.rlw_state, RLW_SIGNAL_SLOW);
        assert_eq!(loaded.state_time, 4321);
        assert!(approx(loaded.drive_speed, 6.25, 1e-4));
        // Original quirk: SaveGameLoad does not overwrite `visibility`.
        assert_eq!(loaded.visibility, RAILVIS_SHOWN);
        assert!(loaded.semaphore_axis_x.is_some());
    }

    // ---- Turnout tests (8 functions) ----

    fn build_turnout_world() -> (RailWorld, FrameId, FrameId, FrameId) {
        let mut world = RailWorld::default();
        let frm = world.create_frame(FRAME_MODEL, "turnout_mesh");
        let r1 = world.create_frame(FRAME_VISUAL, "rail1");
        let r2 = world.create_frame(FRAME_VISUAL, "rail2");
        world.web_path.nodes.push(WebNode {
            pos: Vec3::new(0.0, 0.0, 0.0),
            flags: WEBF_RAIL,
            id: 0x7b,
            conns: Vec::new(),
        });
        world.web_path.nodes.push(WebNode {
            pos: Vec3::new(0.0, 0.0, 10.0),
            flags: WEBF_RAIL,
            id: 0x7c,
            conns: Vec::new(),
        });
        world.web_path.nodes.push(WebNode {
            pos: Vec3::new(10.0, 0.0, 10.0),
            flags: WEBF_RAIL,
            id: 0x7d,
            conns: Vec::new(),
        });
        (world, frm, r1, r2)
    }

    #[test]
    fn turnout_init_save_data_duplicate_and_lifecycle() {
        let (mut world, frm, r1, r2) = build_turnout_world();
        let mut t = TurnoutCore::new(20);
        assert!(!t.init(None, &mut world));
        assert!(t.init(Some(frm), &mut world));

        // SaveData 90-byte exact round-trip.
        t.switched = true;
        t.max_angle = 0.75;
        t.turn_speed = 0.005;
        let mut chunk = Vec::new();
        assert!(t.save_data(&mut chunk));
        assert_eq!(chunk.len(), TURNOUT_CHUNK_SIZE);

        let mut t2 = TurnoutCore::new(21);
        let mut off = 0usize;
        assert!(t2.load_data(&chunk, &mut off));
        assert_eq!(off, TURNOUT_CHUNK_SIZE);
        assert!(t2.switched);
        assert!(approx(t2.max_angle, 0.75, 1e-6));
        assert!(approx(t2.turn_speed, 0.005, 1e-6));

        // DuplicateFrom.
        let mut t3 = TurnoutCore::new(22);
        t3.duplicate_from(&t);
        assert_eq!(t3.switched, t.switched);
        assert_eq!(t3.sound_id, t.sound_id);
        assert_eq!(read_fixed_str32(&t3.rail1_name), "rail1");
        assert_eq!(read_fixed_str32(&t3.rail2_name), "rail2");

        // GameInit (switched = false -> TURNOUT_RAIL1), AI swing to RAIL2, Update, SaveGameLoad, GameDone.
        t.switched = false;
        t.max_angle = 0.5;
        t.turn_speed = 0.004;
        t.game_init(&mut world);
        assert_eq!(t.state, TURNOUT_RAIL1);
        assert!(approx(t.angle, 0.5, 1e-6));
        assert_eq!(world.frames.get(&r1).map(|f| f.on), Some(true));
        assert_eq!(world.frames.get(&r2).map(|f| f.on), Some(false));
        assert_eq!(world.using_objects.len(), 1);
        assert_eq!(world.using_objects[0].action_id, USING_ACTION_USE_SWITCH);
        assert!(t.coll_id.is_some());

        // Start swing -> AI moves angle from +0.5 down to -0.5 over 300ms (0.004 * 300 = 1.2).
        t.start(&mut world);
        assert_eq!(t.state, TURNOUT_TO_RAIL2);
        t.ai(300, &mut world);
        assert_eq!(t.state, TURNOUT_RAIL2);
        assert!(approx(t.angle, -0.5, 1e-6));
        assert_eq!(world.frames.get(&r1).map(|f| f.on), Some(false));
        assert_eq!(world.frames.get(&r2).map(|f| f.on), Some(true));
        assert_eq!(world.wagon_recompile_count, 1);

        // Update refreshes collision sphere (+0.8 along rotated Y).
        t.update(16, &mut world);
        assert!(approx(t.coll_bsphere_pos.magnitude(), 0.8, 1e-3));

        // SaveGameSave (in RAIL2) then swing back to RAIL1, then SaveGameLoad restores RAIL2.
        let mut sg = Vec::new();
        assert!(t.save_game_save(&mut sg, &world));
        assert_eq!(sg.len(), ACTOR_SAVEGAME_SIZE + TURNOUT_SAVEGAME_SIZE);
        t.start(&mut world);
        t.ai(300, &mut world);
        assert_eq!(t.state, TURNOUT_RAIL1);
        assert_eq!(world.wagon_recompile_count, 2);

        let mut sg_off = 0usize;
        assert!(t.save_game_load(&sg, &mut sg_off, &mut world));
        assert_eq!(sg_off, sg.len());
        assert_eq!(t.state, TURNOUT_RAIL2);
        assert!(approx(t.angle, -0.5, 1e-6));
        assert_eq!(world.frames.get(&r2).map(|f| f.on), Some(true));
        assert_eq!(world.frames.get(&r1).map(|f| f.on), Some(false));

        // GameDone cleans up collision, sound, using object, and web connection.
        t.game_done(&mut world);
        assert!(t.coll_id.is_none());
        assert!(t.sound.is_none());
        assert!(world.using_objects.is_empty());
        assert!(world.web_path.nodes[0].conns.is_empty());
    }

    // ---- Wagon tests (6 functions) ----

    #[test]
    fn wagon_init_duplicate_game_init_ai_update_and_save_game() {
        let mut world = RailWorld::default();
        build_rail_loop(&mut world);
        let root = world.create_frame(FRAME_MODEL, "nadzemka");
        if let Some(f) = world.frames.get_mut(&root) {
            f.file_name = "models\\nadzemka.i3d".to_string();
            f.pos = Vec3::new(0.0, 0.0, 2.0);
            f.set_dir(Vec3::UNIT_Z, 0.0);
            f.recompute_matrices();
        }
        let wheel = world.create_frame(FRAME_VISUAL, "nadzemka.KoloFL");
        if let Some(wf) = world.frames.get_mut(&wheel) {
            wf.hr_bvol_w.bbox = BBox {
                min: Vec3::new(-0.5, -0.5, -0.5),
                max: Vec3::new(0.5, 0.5, 0.5),
            };
        }
        world.add_child(root, wheel);

        let mut w = WagonCore::new(30);
        w.num_wagons = 1;
        assert!(w.init(Some(root), &mut world));

        // DuplicateFrom is a no-op matching C_actor::DuplicateFrom.
        let mut w_other = WagonCore::new(31);
        w_other.max_speed = 99.0;
        w.duplicate_from(&w_other);
        assert!(approx(w.max_speed, 5.0, 1e-6));

        // GameInit discovers wheel, opens nadzemka.wav, spawns carriage, sets deactivate_count=2.
        w.game_init(&mut world);
        assert_eq!(w.deactivate_count, 2);
        assert_eq!(w.wheel_frames, vec![wheel]);
        assert!(approx(w.inv_wheel_radius, 2.0, 1e-5));
        assert!(w.sound.is_some());
        assert_eq!(w.wagon_frames.len(), 1);
        assert!(w.coll_id.is_some());

        // AI first tick attaches to nearest rail node; second tick drives & accelerates.
        w.ai(100, &mut world);
        assert!(!w.back_nodes.is_empty());
        w.ai(500, &mut world);
        assert!(w.drive_speed > 0.0);

        // Update rotates wheel and counts deactivate_count down to ACTSTATE_INACTIVE.
        let rot_before = world.frames.get(&wheel).map(|f| f.rot);
        w.update(500, &mut world);
        assert_eq!(w.deactivate_count, 1);
        assert_eq!(w.base.act_state, ACTSTATE_ACTIVE);
        let rot_after = world.frames.get(&wheel).map(|f| f.rot);
        assert_ne!(rot_before, rot_after);
        w.update(500, &mut world);
        assert_eq!(w.deactivate_count, 0);
        assert_eq!(w.base.act_state, ACTSTATE_INACTIVE);

        // Stopped wait resumes after > 10000 ms.
        w.stopped = true;
        w.stop_time = 9500;
        w.ai(600, &mut world);
        assert!(!w.stopped);
        assert_eq!(w.stop_time, 0);

        // Blocker cleared when blocker is active.
        let mut blk = WorldActorInfo::new(32, ACTOR_WAGON);
        blk.number = 77;
        blk.act_state = ACTSTATE_ACTIVE;
        world.actors.insert(32, blk);
        let mut ev = WorldActorInfo::new(33, ACTOR_DETECTOR);
        ev.number = 88;
        world.actors.insert(33, ev);
        w.blocker = Some(32);
        w.event_actor = Some(33);
        w.event_id = 5;

        // SaveGameSave exact byte layout: 13 + 0x5f + 4*(fwd + back).
        let mut sg = Vec::new();
        assert!(w.save_game_save(&mut sg, &world));
        let expected_len = ACTOR_SAVEGAME_SIZE
            + WAGON_SAVEGAME_HEADER_SIZE
            + 4 * (w.forward_nodes.len() + w.back_nodes.len());
        assert_eq!(sg.len(), expected_len);

        let mut w_loaded = WagonCore::new(30);
        assert!(w_loaded.init(Some(root), &mut world));
        let mut off = 0usize;
        assert!(w_loaded.save_game_load(&sg, &mut off, &mut world));
        assert_eq!(off, sg.len());
        assert_eq!(w_loaded.blocker, Some(32));
        assert_eq!(w_loaded.event_actor, Some(33));
        assert_eq!(w_loaded.event_id, 5);
        assert_eq!(w_loaded.back_nodes, w.back_nodes);

        // AI clears active blocker.
        w.ai(100, &mut world);
        assert!(w.blocker.is_none());
    }

    // ---- Rail Generator test (1 function) ----

    #[test]
    fn rail_generator_save_data_round_trips_exact_9_bytes() {
        // Rail Generator test (1 function)
        let mut gen = RailGeneratorCore::new(40);
        gen.num_vehicles = 3;
        gen.ai_period = 7500;
        let mut chunk = Vec::new();
        assert!(gen.save_data(&mut chunk));
        assert_eq!(chunk.len(), RAIL_GENERATOR_CHUNK_SIZE);
        assert_eq!(chunk[0], 0);
        assert_eq!(&chunk[1..5], &3_u32.to_le_bytes());
        assert_eq!(&chunk[5..9], &7500_u32.to_le_bytes());

        let mut loaded = RailGeneratorCore::new(41);
        let mut off = 0usize;
        assert!(loaded.load_data(&chunk, &mut off));
        assert_eq!(off, RAIL_GENERATOR_CHUNK_SIZE);
        assert_eq!(loaded.num_vehicles, 3);
        assert_eq!(loaded.ai_period, 7500);
    }

    #[test]
    fn railway_collision_hands_struck_passenger_to_traffic_and_don_ocas() {
        let mut world = RailWorld::default();
        build_rail_loop(&mut world);
        let model = build_tram_model(&mut world, "models\\salina.i3d");
        world.actors.insert(3, WorldActorInfo::new(3, ACTOR_DON_OCAS));
        world.don_ocas_actor = Some(3);

        let mut rlw = RailwayCore::new(10);
        rlw.num_wagons = 0;
        assert!(rlw.init(Some(model), &mut world));
        rlw.game_init(&mut world);

        let pax_fid = world.create_frame(FRAME_MODEL, "pax_boarding");
        let mut pax = RailHuman::new(world.alloc_person_id(), false);
        pax.frame_model = Some(pax_fid);
        pax.state = RH_TO_ENTRY;
        rlw.persons.push(pax);
        rlw.lock_count = 1;

        let res = rlw.collision(
            &CollisionEvent {
                other_actor: 99,
                hit_pos: Vec3::new(1.0, 1.0, 1.0),
                vel: Vec3::new(6.0, 0.0, 0.0),
                normal: Vec3::UNIT_X,
                mass: 1000.0,
                frame: Some(pax_fid),
            },
            &mut world,
        );
        assert!(!res);
        assert_eq!(rlw.lock_count, 0);
        assert_eq!(world.free_persons.len(), 1);
        assert_eq!(world.free_persons[0].model_frame, pax_fid);
        assert_eq!(
            world.actors.get(&3).map(|a| a.received_collisions.len()),
            Some(1)
        );
    }

    #[test]
    fn wagon_ai_sphere_sweep_handles_car_wagon_pedestrian_and_world() {
        let mut world = RailWorld::default();
        build_rail_loop(&mut world);
        let root = world.create_frame(FRAME_MODEL, "nadzemka");
        if let Some(f) = world.frames.get_mut(&root) {
            f.pos = Vec3::new(0.0, 0.0, 2.0);
            f.set_dir(Vec3::UNIT_Z, 0.0);
            f.recompute_matrices();
        }
        let mut w = WagonCore::new(30);
        assert!(w.init(Some(root), &mut world));
        w.game_init(&mut world);
        w.ai(100, &mut world);
        w.drive_speed = 4.0;

        // 1. Hit car -> records DoCollisionStatic impulse.
        world.actors.insert(50, WorldActorInfo::new(50, ACTOR_CAR));
        world.sphere_sweep_hit = Some(SphereSweepHit {
            flags: COLLHF_DYNAMIC,
            frame: None,
            owner_actor: Some(50),
            hit_pos: Vec3::new(0.0, 0.0, 8.0),
            normal: Vec3::UNIT_Z,
        });
        w.ai(100, &mut world);
        assert_eq!(
            world.actors.get(&50).map(|a| a.car_static_impulses.len()),
            Some(1)
        );

        // 2. Hit pedestrian -> pushes perpendicular side impulse.
        let ped_frm = world.create_frame(FRAME_MODEL, "ped01");
        if let Some(pf) = world.frames.get_mut(&ped_frm) {
            pf.pos = Vec3::new(1.0, 0.0, 8.0);
            pf.recompute_matrices();
        }
        let mut ped = WorldActorInfo::new(51, ACTOR_HUMAN);
        ped.frame = Some(ped_frm);
        world.actors.insert(51, ped);
        world.sphere_sweep_hit = Some(SphereSweepHit {
            flags: COLLHF_DYNAMIC,
            frame: Some(ped_frm),
            owner_actor: Some(51),
            hit_pos: Vec3::new(1.0, 0.0, 8.0),
            normal: Vec3::UNIT_X,
        });
        w.ai(100, &mut world);
        assert_eq!(
            world.actors.get(&51).map(|a| a.received_collisions.len()),
            Some(1)
        );

        // 3. Hit inactive wagon -> sets blocker and stops drive_speed.
        let mut blk = WorldActorInfo::new(52, ACTOR_WAGON);
        blk.act_state = ACTSTATE_INACTIVE;
        world.actors.insert(52, blk);
        world.sphere_sweep_hit = Some(SphereSweepHit {
            flags: COLLHF_DYNAMIC,
            frame: None,
            owner_actor: Some(52),
            hit_pos: Vec3::new(0.0, 0.0, 10.0),
            normal: Vec3::UNIT_Z,
        });
        w.ai(100, &mut world);
        assert_eq!(w.blocker, Some(52));
        // Collide zeroes drive_speed, then AI's trailing acceleration step adds 100 * 0.5 * 0.001 = 0.05.
        assert!(approx(w.drive_speed, 0.05, 1e-5));

        // 4. Hit static dynamic collision (no owner actor) -> emits script event & ACTSTATE_NONE.
        w.blocker = None;
        w.event_actor = Some(60);
        w.event_id = 99;
        world.sphere_sweep_hit = Some(SphereSweepHit {
            flags: COLLHF_DYNAMIC,
            frame: None,
            owner_actor: None,
            hit_pos: Vec3::new(0.0, 0.0, 12.0),
            normal: Vec3::UNIT_Z,
        });
        w.ai(100, &mut world);
        assert_eq!(w.base.act_state, ACTSTATE_NONE);
        assert_eq!(world.script_events, vec![(60, 99)]);
    }
}
