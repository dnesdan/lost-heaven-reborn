#![forbid(unsafe_code)]
//! Day 3 VC6 Parity Port — Player, Grenade, Bridge & Detector Actors (`Game.exe`).
//!
//! Faithful pure-std behavioral ports of all 32 missing VC6-matched functions across:
//! - `game/actors/C_player.cpp` (9 functions):
//!   - `C_player::Init` (`0x0058f260`, RVA `0x18f260`) -> [`PlayerActor::init`]
//!   - `C_player::DuplicateFrom` (`0x0058f290`, RVA `0x18f290`) -> [`PlayerActor::duplicate_from`]
//!   - `C_player::SaveData` (`0x0058f2a0`, RVA `0x18f2a0`) -> [`PlayerActor::save_data`]
//!   - `C_player::LoadData` (`0x0058f2c0`, RVA `0x18f2c0`) -> [`PlayerActor::load_data`]
//!   - `C_player::SaveGameSave` (`0x0058f2f0`, RVA `0x18f2f0`) -> [`PlayerActor::save_game_save`]
//!   - `C_player::SaveGameLoad` (`0x0058f380`, RVA `0x18f380`) -> [`PlayerActor::save_game_load`]
//!   - `C_player::Death` (`0x0058f4a0`, RVA `0x18f4a0`) -> [`PlayerActor::death`]
//!   - `C_player::AI` (`0x005937b0`, RVA `0x1937b0`) -> [`PlayerActor::ai`]
//!   - `C_player::Update` (`0x00594050`, RVA `0x194050`) -> [`PlayerActor::update`]
//! - `game/actors/C_grenade.cpp` (8 functions):
//!   - `C_grenade::Update` (`0x00430a60`, RVA `0x30a60`) -> [`GrenadeActor::update`]
//!   - `C_grenade::AI` (`0x004452c0`, RVA `0x452c0`) -> [`GrenadeActor::ai`]
//!   - `C_grenade::GameDone` (`0x00445650`, RVA `0x45650`) -> [`GrenadeActor::game_done`]
//!   - `C_grenade::SaveGameGetSize` (`0x00445670`, RVA `0x45670`) -> [`GrenadeActor::save_game_get_size`]
//!   - `C_grenade::SaveGameSave` (`0x00445680`, RVA `0x45680`) -> [`GrenadeActor::save_game_save`]
//!   - `C_grenade::SaveGameLoad` (`0x00445710`, RVA `0x45710`) -> [`GrenadeActor::save_game_load`]
//!   - `C_grenade::Collision` (`0x004457a0`, RVA `0x457a0`) -> [`GrenadeActor::collision`]
//!   - `C_grenade::Hit` (`0x004457d0`, RVA `0x457d0`) -> [`GrenadeActor::hit`]
//! - `game/actors/C_bridge.cpp` (7 functions):
//!   - `C_bridge::Init` (`0x00567e70`, RVA `0x167e70`) -> [`BridgeActor::init`]
//!   - `C_bridge::AI` (`0x00567fb0`, RVA `0x167fb0`) -> [`BridgeActor::ai`]
//!   - `C_bridge::Update` (`0x00568540`, RVA `0x168540`) -> [`BridgeActor::update`]
//!   - `C_bridge::GameInit` (`0x00569510`, RVA `0x169510`) -> [`BridgeActor::game_init`]
//!   - `C_bridge::LoadData` (`0x0056a6b0`, RVA `0x16a6b0`) -> [`BridgeActor::load_data`]
//!   - `C_bridge::SaveGameSave` (`0x0056a790`, RVA `0x16a790`) -> [`BridgeActor::save_game_save`]
//!   - `C_bridge::Collision` (`0x0056a7e0`, RVA `0x16a7e0`) -> [`BridgeActor::collision`]
//! - `game/actors/C_detector.cpp` (7 functions) & `game/actors/C_detector.h` (1 function):
//!   - `C_detector::DuplicateFrom` (`0x004329c0`, RVA `0x329c0`) -> [`DetectorActor::duplicate_from`]
//!   - `C_detector::SaveData` (`0x00432ac0`, RVA `0x32ac0`) -> [`DetectorActor::save_data`]
//!   - `C_detector::LoadData` (`0x00432b20`, RVA `0x32b20`) -> [`DetectorActor::load_data`]
//!   - `C_detector::AI` (`0x00432d70`, RVA `0x32d70`) -> [`DetectorActor::ai`]
//!   - `C_detector::DecodeParams` (`0x00433ce0`, RVA `0x33ce0`) -> [`DetectorActor::decode_params`]
//!   - `C_detector::DecodeInstruction` (`0x00433cf0`, RVA `0x33cf0`) -> [`DetectorActor::decode_instruction`]
//!   - `C_detector::DecompileCommand` (`0x00433d00`, RVA `0x33d00`) -> [`DetectorActor::decompile_command`]
//!   - `C_detector::GetProgram` (`0x00434020`, RVA `0x34020`) -> [`DetectorActor::get_program`]

use std::f32::consts::PI;
use std::ops::{Add, AddAssign, Mul, MulAssign, Neg, Sub, SubAssign};

// ============================================================================
// Constants (exact Game.exe / LS3DF / mafia-re VC6 values)
// ============================================================================

/// Zero-epsilon matching LS3DF `MRG_ZERO` (`ls3df.h`).
pub const MRG_ZERO: f32 = 1.0e-8;

// Actor type identifiers (`C_actor.h`)
pub const ACTOR_ACTOR: i32 = 1;
pub const ACTOR_PLAYER: i32 = 2;
pub const ACTOR_HUMAN: i32 = 3;
pub const ACTOR_CAR: i32 = 4;
pub const ACTOR_DETECTOR: i32 = 5;
pub const ACTOR_RAILWAY: i32 = 8;
pub const ACTOR_BOTTLE: i32 = 0x0a;
pub const ACTOR_GRENADE: i32 = 0x0e;
pub const ACTOR_BRIDGE: i32 = 0x14;
pub const ACTOR_ENTITY: i32 = 0x1b;

// Actor subtypes (`C_actor.h`)
pub const ACTORSUB_HUMAN: i32 = 2;
pub const ACTORSUB_CAR_EX: i32 = 3;

// Actor states (`C_actor.h`)
pub const ACTSTATE_ACTIVE: i32 = 0;
pub const ACTSTATE_INACTIVE: i32 = 1;
pub const ACTSTATE_NONE: i32 = 2;

// Hit types and body parts (`C_actor.h`, `C_human.h`)
pub const HIT_SHOT: i32 = 0;
pub const HIT_STROKE: i32 = 1;
pub const HIT_EXPLOSION: i32 = 2;
pub const HIT_LANDING: i32 = 6;
pub const HIT_PART_BODY: u32 = 5;

// Human properties, types, voices & actions (`C_human.h`)
pub const HUMAN_PROPERTY_COUNT: usize = 16;
pub const HUMAN_PROPERTY_ENERGY: usize = 1;
pub const HUMAN_PROPERTY_ENERGY_HAND_L: usize = 2;
pub const HUMAN_PROPERTY_ENERGY_HAND_R: usize = 3;
pub const HUMAN_PROPERTY_ENERGY_LEG_L: usize = 4;
pub const HUMAN_PROPERTY_ENERGY_LEG_R: usize = 5;
pub const HUMAN_PROPERTY_SHOOTING: usize = 10;

pub const HUMAN_TYPE_PLAYER: u32 = 1;
pub const HUMAN_VOICE_PLAYER: i32 = 3;

pub const HUMAN_ACTION_STAND: i32 = 1;
pub const HUMAN_ACTION_WALK: i32 = 2;
pub const HUMAN_ACTION_CAR: i32 = 9;
pub const HUMAN_ACTION_STEAL: i32 = 10;

// Weapon kinds (`g_material.h`)
pub const WEAPON_KIND_FISTS: i32 = 0;

// Player savegame (`C_player.h`)
pub const PLAYER_SAVEGAME_VERSION: u8 = 1;
pub const PLAYER_SAVEGAME_SIZE: usize = 0x22;

// Controls & input (`g_loadsave.h`, `IGraph.h`)
pub const NUM_CONTROLS: usize = 60;
pub const CTRL_ACTION: usize = 0x0a;
pub const CTRL_OBJECTIVES: usize = 0x1e;
pub const CTRL_CAMERA: usize = 0x3a;
pub const CTRL_SECONDARY: usize = 1;
pub const MBUT_LEFT: u32 = 1;

// Camera modes (`g_camera.h`)
pub const CAMERA_CP_SNIPER: u32 = 5;
pub const CAMERA_NEXT: u32 = u32::MAX;

// HUD indicator flags (`g_indicators.h`)
pub const INDF_ACTION: u32 = 0x200;
pub const INDF_THIEF: u32 = 0x1000;
pub const INDF_CAR_DAMAGE: u32 = 0x10000;

// Mission options (`Mission.h`)
pub const OPTION_LOW: i32 = 0;
pub const OPTION_MEDIUM: i32 = 1;
pub const OPTION_HIGH: i32 = 2;

// Actor / Bottle / Grenade savegames (`C_actor.h`, `C_bottle.h`, `C_grenade.h`)
pub const ACTOR_SAVEGAME_VERSION: u8 = 3;
pub const ACTOR_SAVEGAME_SIZE: usize = 0x0d;
pub const BOTTLE_SAVEGAME_SIZE: usize = 0x53;
pub const GRENADE_SAVEGAME_VERSION: u8 = 1;
pub const GRENADE_SAVEGAME_SIZE: usize = 0x1d;
pub const GRENADE_SOUND_DIST_SQ: f32 = 400.0;
pub const GRENADE_FALL_SPEED_LIMIT: f32 = 50.0;
pub const SOUND_EXPLOSION: u32 = 0x12;
pub const PARTICLE_GRENADE_FIRE: i32 = 8;

// Bridge states, routes, sounds & collision constants (`C_bridge.h`, `C_bridge.cpp`, `g_c_glob.h`, `g_colls.h`)
pub const BRIDGE_DOWN: i32 = 0;
pub const BRIDGE_SIGNAL: i32 = 1;
pub const BRIDGE_START: i32 = 2;
pub const BRIDGE_RAISING: i32 = 3;
pub const BRIDGE_UP: i32 = 4;
pub const BRIDGE_LOWERING: i32 = 5;

pub const PARNIK_ROUTES: usize = 4;
pub const PARNIK_NODES: usize = 7;
pub const PARNIKS: usize = 2;
pub const PARNIK_NO_ROUTE: i32 = 0xffff;

pub const SOUND_BRIDGE_RAISE: u32 = 0x71;
pub const SOUND_BRIDGE_UP: u32 = 0x72;
pub const SOUND_BRIDGE_LOWER: u32 = 0x73;
pub const SOUND_BRIDGE_DOWN: u32 = 0x74;
pub const SOUND_BRIDGE_SIGNAL: u32 = 0xb5;
pub const SOUND_BRIDGE_START: u32 = 0xb6;
pub const SOUND_PARNIK_HORN: u32 = 0x146;

pub const VOLTYPE_XTOBB: u32 = 0x80;
pub const VOLTYPE_OBB: u32 = 0x83;
pub const COLLHF_MOVING: u32 = 0x10000;
pub const DYNCOLL_OBB: u32 = 0x40;
pub const DYNCOLLF_TRACK: u32 = 0x20_0000;

pub const I3DSOUND_AMBIENT: u32 = 0;
pub const I3DSOUND_POINT: u32 = 1;
pub const ENUMF_VISUAL: u32 = 0x2;
pub const ENUMF_DUMMY: u32 = 0x100;
pub const ENUMF_ALL: u32 = 0xffff;

// Detector / Program command IDs (`C_program.h`)
pub const CMD_LABEL: i32 = 0;
pub const CMD_GOTO: i32 = 1;
pub const CMD_GOSUB: i32 = 2;
pub const CMD_RETURN: i32 = 3;
pub const CMD_WAIT: i32 = 4;
pub const CMD_END: i32 = 6;
pub const CMD_DIM_FLT: i32 = 7;
pub const CMD_DETECTOR_ISSIGNAL: i32 = 27;
pub const CMD_DETECTOR_SETSIGNAL: i32 = 28;
pub const CMD_DETECTOR_INRANGE: i32 = 29;
pub const CMD_DETECTOR_WAITFORUSE: i32 = 32;
pub const CMD_DETECTOR_WAITFORHIT: i32 = 33;
pub const CMD_PROGRAM_STORAGE: i32 = 38;
pub const CMD_DETECTOR_CREATEDYNCOLL: i32 = 259;
pub const CMD_DETECTOR_ERASEDYNCOLL: i32 = 260;

/// Safe opaque handles for actors, frames, sounds, and collision objects.
pub type ActorId = u32;
pub type FrameId = u32;
pub type SoundId = u32;
pub type CollId = u32;

// ============================================================================
// Self-Contained LS3DF Math & Binary Serialization Helpers
// ============================================================================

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

    #[inline]
    pub const fn new(x: f32, y: f32, z: f32) -> Self {
        Self { x, y, z }
    }

    #[inline]
    pub fn magnitude2(self) -> f32 {
        self.x * self.x + self.y * self.y + self.z * self.z
    }

    /// Exact `S_vector::Magnitude` (`I3d_math.h`).
    #[inline]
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

    /// Exact `S_vector::Normalize` (`I3d_math.h`).
    #[inline]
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

    /// Row-vector transform by 4x4 affine matrix (`p * m`).
    #[inline]
    pub fn transform(self, m: &Mat4) -> Self {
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

impl Neg for Vec3 {
    type Output = Self;
    #[inline]
    fn neg(self) -> Self {
        Self::new(-self.x, -self.y, -self.z)
    }
}

/// 4x4 row-major matrix matching LS3DF `S_matrix` (row 3 holds translation).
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

    #[inline]
    pub const fn translation(v: Vec3) -> Self {
        Self {
            m: [
                [1.0, 0.0, 0.0, 0.0],
                [0.0, 1.0, 0.0, 0.0],
                [0.0, 0.0, 1.0, 0.0],
                [v.x, v.y, v.z, 1.0],
            ],
        }
    }

    /// Standard row-major 4x4 matrix product (`lhs * rhs`).
    #[inline]
    pub fn mul_mat(&self, rhs: &Self) -> Self {
        let mut out = [[0.0f32; 4]; 4];
        for (r, out_row) in out.iter_mut().enumerate() {
            for (c, out_cell) in out_row.iter_mut().enumerate() {
                *out_cell = self.m[r][0] * rhs.m[0][c]
                    + self.m[r][1] * rhs.m[1][c]
                    + self.m[r][2] * rhs.m[2][c]
                    + self.m[r][3] * rhs.m[3][c];
            }
        }
        Self { m: out }
    }

    /// General 4x4 matrix inverse matching `S_matrix::Invert` / `S_matrix::Inverse`.
    pub fn invert(&self) -> Self {
        let a = &self.m;
        let s0 = a[0][0] * a[1][1] - a[1][0] * a[0][1];
        let s1 = a[0][0] * a[1][2] - a[1][0] * a[0][2];
        let s2 = a[0][0] * a[1][3] - a[1][0] * a[0][3];
        let s3 = a[0][1] * a[1][2] - a[1][1] * a[0][2];
        let s4 = a[0][1] * a[1][3] - a[1][1] * a[0][3];
        let s5 = a[0][2] * a[1][3] - a[1][2] * a[0][3];

        let c5 = a[2][2] * a[3][3] - a[3][2] * a[2][3];
        let c4 = a[2][1] * a[3][3] - a[3][1] * a[2][3];
        let c3 = a[2][1] * a[3][2] - a[3][1] * a[2][2];
        let c2 = a[2][0] * a[3][3] - a[3][0] * a[2][3];
        let c1 = a[2][0] * a[3][2] - a[3][0] * a[2][2];
        let c0 = a[2][0] * a[3][1] - a[3][0] * a[2][1];

        let det = s0 * c5 - s1 * c4 + s2 * c3 + s3 * c2 - s4 * c1 + s5 * c0;
        if det.abs() <= MRG_ZERO {
            return Self::IDENTITY;
        }
        let inv_det = 1.0 / det;
        Self {
            m: [
                [
                    (a[1][1] * c5 - a[1][2] * c4 + a[1][3] * c3) * inv_det,
                    (-a[0][1] * c5 + a[0][2] * c4 - a[0][3] * c3) * inv_det,
                    (a[3][1] * s5 - a[3][2] * s4 + a[3][3] * s3) * inv_det,
                    (-a[2][1] * s5 + a[2][2] * s4 - a[2][3] * s3) * inv_det,
                ],
                [
                    (-a[1][0] * c5 + a[1][2] * c2 - a[1][3] * c1) * inv_det,
                    (a[0][0] * c5 - a[0][2] * c2 + a[0][3] * c1) * inv_det,
                    (-a[3][0] * s5 + a[3][2] * s2 - a[3][3] * s1) * inv_det,
                    (a[2][0] * s5 - a[2][2] * s2 + a[2][3] * s1) * inv_det,
                ],
                [
                    (a[1][0] * c4 - a[1][1] * c2 + a[1][3] * c0) * inv_det,
                    (-a[0][0] * c4 + a[0][1] * c2 - a[0][3] * c0) * inv_det,
                    (a[3][0] * s4 - a[3][1] * s2 + a[3][3] * s0) * inv_det,
                    (-a[2][0] * s4 + a[2][1] * s2 - a[2][3] * s0) * inv_det,
                ],
                [
                    (-a[1][0] * c3 + a[1][1] * c1 - a[1][2] * c0) * inv_det,
                    (a[0][0] * c3 - a[0][1] * c1 + a[0][2] * c0) * inv_det,
                    (-a[3][0] * s3 + a[3][1] * s1 - a[3][2] * s0) * inv_det,
                    (a[2][0] * s3 - a[2][1] * s1 + a[2][2] * s0) * inv_det,
                ],
            ],
        }
    }
}

impl Default for Mat4 {
    fn default() -> Self {
        Self::IDENTITY
    }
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

/// Safe binary cursor for `SaveGameSave`/`SaveGameLoad` (`void **buf`).
#[derive(Debug, Clone, Default)]
pub struct SaveBuffer {
    pub data: Vec<u8>,
    pub pos: usize,
}

impl SaveBuffer {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn from_bytes(data: Vec<u8>) -> Self {
        Self { data, pos: 0 }
    }

    #[inline]
    pub fn remaining(&self) -> usize {
        self.data.len().saturating_sub(self.pos)
    }

    #[inline]
    pub fn write_bytes(&mut self, bytes: &[u8]) {
        let end = self.pos + bytes.len();
        if end > self.data.len() {
            self.data.resize(end, 0);
        }
        self.data[self.pos..end].copy_from_slice(bytes);
        self.pos = end;
    }

    /// Writes bytes at the current cursor WITHOUT advancing `pos`
    /// (required for exact `C_bridge::SaveGameSave` VC6 parity).
    #[inline]
    pub fn write_bytes_in_place(&mut self, bytes: &[u8]) {
        let end = self.pos + bytes.len();
        if end > self.data.len() {
            self.data.resize(end, 0);
        }
        self.data[self.pos..end].copy_from_slice(bytes);
    }

    #[inline]
    pub fn write_u8(&mut self, v: u8) {
        self.write_bytes(&[v]);
    }

    #[inline]
    pub fn write_bool(&mut self, v: bool) {
        self.write_u8(u8::from(v));
    }

    #[inline]
    pub fn write_u16(&mut self, v: u16) {
        self.write_bytes(&v.to_le_bytes());
    }

    #[inline]
    pub fn write_i32(&mut self, v: i32) {
        self.write_bytes(&v.to_le_bytes());
    }

    #[inline]
    pub fn write_f32(&mut self, v: f32) {
        self.write_bytes(&v.to_le_bytes());
    }

    #[inline]
    pub fn read_exact<const N: usize>(&mut self) -> Option<[u8; N]> {
        if self.remaining() < N {
            return None;
        }
        let mut out = [0u8; N];
        out.copy_from_slice(&self.data[self.pos..self.pos + N]);
        self.pos += N;
        Some(out)
    }

    #[inline]
    pub fn read_u8(&mut self) -> Option<u8> {
        self.read_exact::<1>().map(|b| b[0])
    }

    #[inline]
    pub fn read_bool(&mut self) -> Option<bool> {
        self.read_u8().map(|b| b != 0)
    }

    #[inline]
    pub fn read_u16(&mut self) -> Option<u16> {
        self.read_exact::<2>().map(u16::from_le_bytes)
    }

    #[inline]
    pub fn read_i32(&mut self) -> Option<i32> {
        self.read_exact::<4>().map(i32::from_le_bytes)
    }

    #[inline]
    pub fn read_f32(&mut self) -> Option<f32> {
        self.read_exact::<4>().map(f32::from_le_bytes)
    }

    #[inline]
    pub fn read_vec(&mut self, len: usize) -> Option<Vec<u8>> {
        if self.remaining() < len {
            return None;
        }
        let out = self.data[self.pos..self.pos + len].to_vec();
        self.pos += len;
        Some(out)
    }
}

/// Safe chunk buffer for `C_chunk` `SaveData` / `LoadData`.
pub type ChunkBuffer = SaveBuffer;

/// Bundled collision callback arguments matching `C_actor::Collision`.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct CollisionParams {
    pub actor_id: Option<ActorId>,
    pub actor_type: i32,
    pub v1: Vec3,
    pub v2: Vec3,
    pub v3: Vec3,
    pub force: f32,
    pub frame: Option<FrameId>,
}

/// Bundled hit callback arguments matching `C_actor::Hit`.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct HitParams {
    pub hit_type: i32,
    pub v1: Vec3,
    pub v2: Vec3,
    pub v3: Vec3,
    pub force: f32,
    pub attacker: Option<ActorId>,
    pub part: u32,
    pub frame: Option<FrameId>,
}

// ============================================================================
// Section 1: C_player (game/actors/C_player.cpp — 9 functions)
// ============================================================================

/// Summary of the car the player currently occupies or uses (`C_car` / `C_railway`).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct PlayerVehicleInfo {
    pub actor_id: ActorId,
    pub actor_type: i32,
    pub subtype: i32,
    pub speed: f32,
    pub gear: i32,
    pub auto_gearing: bool,
    pub rotations: f32,
    pub max_rotations: f32,
    pub tank_fuel: f32,
    pub tank_size: f32,
    pub odometer: f32,
    pub car_energy: f32,
}

/// Host interface for `C_player` base-class hooks, camera, HUD indicators, controls, and police.
pub trait PlayerHost {
    fn human_init(&mut self, frm: Option<FrameId>) -> bool;
    fn human_duplicate_from(&mut self, src_actor: ActorId);
    fn human_save_data(&mut self, chunk: &mut ChunkBuffer) -> bool;
    fn human_load_data(&mut self, chunk: &mut ChunkBuffer) -> bool;
    fn human_save_game_save(&mut self, buf: &mut SaveBuffer) -> bool;
    fn human_save_game_load(&mut self, buf: &mut SaveBuffer) -> bool;
    fn human_death(&mut self);
    fn human_ai(&mut self, time: u32);
    fn human_update(&mut self, time: u32);

    fn is_active_player(&self) -> bool;
    fn camera_mode(&self) -> u32;
    fn camera_look_from_eyes(&self) -> bool;
    fn camera_is_inside_view(&self) -> bool;
    fn camera_world_pos_dir(&self) -> (Vec3, Vec3);
    fn camera_set_mode(&mut self, mode: u32, flag: bool);
    fn camera_set_recoil(&mut self, recoil: f32);
    fn camera_enable_free_look(&mut self, on: bool, reset: bool);
    fn set_sniper_mode(&mut self, on: bool);

    fn indicator_player_set_lives(&mut self, lives: u32);
    fn indicator_set_aimed(&mut self);
    fn indicator_set_car_damage(&mut self, damage: f32);
    fn indicator_add_flags(&mut self, flags: u32);
    fn indicator_remove_flags(&mut self, flags: u32);
    fn indicator_tachometr_set_gear(&mut self, gear: i32, auto_gearing: bool);
    fn indicator_tachometr_set_values(
        &mut self,
        speed: f32,
        rpm_ratio: f32,
        fuel_ratio: f32,
        odometer: f32,
    );
    fn indicator_player_set_accuracy(&mut self, accuracy: f32);

    fn control_values(&self) -> [f32; NUM_CONTROLS];
    fn control_pressed(&self) -> [f32; NUM_CONTROLS];
    fn mouse_buttons(&self) -> u32;
    fn is_racing(&self) -> bool;

    fn frame_set_on(&mut self, frm: FrameId, on: bool);
    fn car_set_inside_view(&mut self, car_id: ActorId, hide: bool);
    fn car_show_energy(&self, car_id: ActorId) -> f32;
    fn objectives_display(&mut self);

    fn set_alpha(&mut self, alpha: f32);
    fn ai_walk(&mut self, time: u32, values: &[f32; NUM_CONTROLS], pressed: &[f32; NUM_CONTROLS]);
    fn ai_drive(&mut self, time: u32, values: &[f32; NUM_CONTROLS], pressed: &[f32; NUM_CONTROLS]);
    fn ai_car_fire(
        &mut self,
        time: u32,
        values: &[f32; NUM_CONTROLS],
        pressed: &[f32; NUM_CONTROLS],
    );
    fn pose_null_rotate(&mut self);
    fn pose_set_aimed(&mut self, pos: Vec3);
    fn pose_set_normal(&mut self, pos: Vec3);
    fn can_aimed(&self) -> bool;
    fn do_aimed(&mut self, on: bool);
    fn do_ab_owner_car(&mut self);
    fn do_ab_owner_null(&mut self);
    fn stop_3d_sound(&mut self, sound_id: i32, immediate: bool, fade: f32);
    fn police_car_steal(&mut self, stealing: bool, flag: bool);
}

/// Pure-std behavioral model of `C_player` (`game/actors/C_player.h`, `C_player.cpp`).
#[derive(Debug, Clone, PartialEq)]
pub struct PlayerActor {
    pub actor_type: i32,
    pub voice_type: i32,
    pub human_type: u32,
    pub frame: Option<FrameId>,
    pub alive: bool,
    pub dead: bool,
    pub properties: [f32; HUMAN_PROPERTY_COUNT],
    pub max_properties: [f32; HUMAN_PROPERTY_COUNT],
    pub action_state: i32,
    pub action_time: i32,
    pub steal_time: i32,
    pub steal_sound: i32,
    pub stealing_car: Option<ActorId>,
    pub weapon_kind: i32,
    pub weapon_model: Option<FrameId>,
    pub weapon_model2: Option<FrameId>,
    pub aimed: bool,
    pub loading_shells: bool,
    pub fire_held: bool,
    pub crouching: bool,
    pub look_frame: Option<FrameId>,
    pub seat: i32,
    pub car: Option<PlayerVehicleInfo>,
    pub using_car: Option<PlayerVehicleInfo>,

    // C_player-specific state (`C_player.h`)
    pub primary_controls: u16,
    pub turn_last: f32,
    pub turn_idle: f32,
    pub turn_pending: f32,
    pub fade_alpha: f32,
    pub fade_target: f32,
    pub recoil: f32,
    pub aim_time: i32,
    pub horn: bool,
    pub always_run: bool,
    pub controls_locked: bool,
    pub manual_gearing: bool,
    pub car_damage_time: i32,
    pub damage_car: Option<ActorId>,
    pub menu_choice: bool,
    pub car_free_look: bool,
    /// Mirrors static `C_player::can_car_damage` (`0x6478b0`).
    pub can_car_damage: bool,
}

impl Default for PlayerActor {
    fn default() -> Self {
        Self::new()
    }
}

impl PlayerActor {
    /// Matches `C_player::C_player()` (`0x58f170`).
    pub fn new() -> Self {
        let mut max_properties = [0.0f32; HUMAN_PROPERTY_COUNT];
        max_properties[HUMAN_PROPERTY_ENERGY_HAND_L] = 40.0;
        max_properties[HUMAN_PROPERTY_ENERGY_HAND_R] = 40.0;
        max_properties[HUMAN_PROPERTY_ENERGY_LEG_L] = 40.0;
        max_properties[HUMAN_PROPERTY_ENERGY_LEG_R] = 40.0;
        max_properties[HUMAN_PROPERTY_ENERGY] = 200.0;
        max_properties[HUMAN_PROPERTY_SHOOTING] = 1.0;

        let properties = max_properties;
        Self {
            actor_type: ACTOR_PLAYER,
            voice_type: HUMAN_VOICE_PLAYER,
            human_type: 0,
            frame: None,
            alive: true,
            dead: false,
            properties,
            max_properties,
            action_state: HUMAN_ACTION_STAND,
            action_time: -1,
            steal_time: 0,
            steal_sound: -1,
            stealing_car: None,
            weapon_kind: WEAPON_KIND_FISTS,
            weapon_model: None,
            weapon_model2: None,
            aimed: false,
            loading_shells: false,
            fire_held: false,
            crouching: false,
            look_frame: None,
            seat: 0,
            car: None,
            using_car: None,
            primary_controls: 0xffff,
            turn_last: 0.0,
            turn_idle: 0.0,
            turn_pending: 0.0,
            fade_alpha: 1.0,
            fade_target: 1.0,
            recoil: 0.0,
            aim_time: 0,
            horn: false,
            always_run: true,
            controls_locked: false,
            manual_gearing: false,
            car_damage_time: -1,
            damage_car: None,
            menu_choice: false,
            car_free_look: false,
            can_car_damage: false,
        }
    }

    #[inline]
    pub fn is_ready(&self) -> bool {
        self.action_state == HUMAN_ACTION_STAND
            || self.action_state == HUMAN_ACTION_WALK
            || self.action_state == HUMAN_ACTION_CAR
    }

    /// `C_player::Init` (`Game.exe` `0x0058f260`, RVA `0x18f260`, `C_player.cpp:91`).
    pub fn init(&mut self, frm: Option<FrameId>, host: &mut dyn PlayerHost) -> bool {
        if !host.human_init(frm) {
            return false;
        }
        self.frame = frm;
        self.human_type = HUMAN_TYPE_PLAYER;
        true
    }

    /// `C_player::DuplicateFrom` (`Game.exe` `0x0058f290`, RVA `0x18f290`, `C_player.cpp:101`).
    pub fn duplicate_from(&mut self, src_actor: ActorId, host: &mut dyn PlayerHost) {
        host.human_duplicate_from(src_actor);
    }

    /// `C_player::SaveData` (`Game.exe` `0x0058f2a0`, RVA `0x18f2a0`, `C_player.cpp:107`).
    pub fn save_data(&self, chunk: &mut ChunkBuffer, host: &mut dyn PlayerHost) -> bool {
        host.human_save_data(chunk)
    }

    /// `C_player::LoadData` (`Game.exe` `0x0058f2c0`, RVA `0x18f2c0`, `C_player.cpp:113`).
    pub fn load_data(&mut self, chunk: &mut ChunkBuffer, host: &mut dyn PlayerHost) -> bool {
        host.human_load_data(chunk)
    }

    /// `C_player::SaveGameSave` (`Game.exe` `0x0058f2f0`, RVA `0x18f2f0`, `C_player.cpp:126`).
    ///
    /// Serializes base `C_human` record followed by the packed 0x22-byte `S_player_savegame`.
    pub fn save_game_save(&self, buf: &mut SaveBuffer, host: &mut dyn PlayerHost) -> bool {
        if !host.human_save_game_save(buf) {
            return false;
        }
        buf.write_u8(PLAYER_SAVEGAME_VERSION);
        buf.write_u16(self.primary_controls);
        buf.write_f32(self.turn_last);
        buf.write_f32(self.turn_idle);
        buf.write_f32(self.turn_pending);
        buf.write_f32(self.fade_alpha);
        buf.write_f32(self.fade_target);
        buf.write_f32(self.recoil);
        buf.write_i32(self.aim_time);
        buf.write_bool(self.horn);
        buf.write_bool(self.always_run);
        buf.write_bool(self.controls_locked);
        true
    }

    /// `C_player::SaveGameLoad` (`Game.exe` `0x0058f380`, RVA `0x18f380`, `C_player.cpp:150`).
    ///
    /// Restores `C_human` and the packed 0x22-byte `S_player_savegame`, resets fade to
    /// `(fade_alpha = 0.0, fade_target = 1.0)`, exits sniper mode if active player, clamps
    /// energy to `max_properties[ENERGY]`, and updates HUD lives and aimed indicators.
    pub fn save_game_load(&mut self, buf: &mut SaveBuffer, host: &mut dyn PlayerHost) -> bool {
        self.save_game_load_inner(buf, host).is_some()
    }

    fn save_game_load_inner(&mut self, buf: &mut SaveBuffer, host: &mut dyn PlayerHost) -> Option<()> {
        if !host.human_save_game_load(buf) || buf.remaining() < PLAYER_SAVEGAME_SIZE {
            return None;
        }
        let saved_pos = buf.pos;
        let version = buf.read_u8()?;
        if version != PLAYER_SAVEGAME_VERSION {
            buf.pos = saved_pos;
            return None;
        }
        self.primary_controls = buf.read_u16()?;
        self.turn_last = buf.read_f32()?;
        self.turn_idle = buf.read_f32()?;
        self.turn_pending = buf.read_f32()?;
        // Exact VC6 parity: saved fade_alpha and fade_target are skipped on load
        let _saved_fade_alpha = buf.read_f32()?;
        let _saved_fade_target = buf.read_f32()?;
        self.recoil = buf.read_f32()?;
        self.aim_time = buf.read_i32()?;
        self.horn = buf.read_bool()?;
        self.always_run = buf.read_bool()?;
        self.controls_locked = buf.read_bool()?;
        self.fade_alpha = 0.0;
        self.fade_target = 1.0;

        if host.is_active_player() {
            if host.camera_mode() == CAMERA_CP_SNIPER {
                host.set_sniper_mode(false);
            }
            if self.properties[HUMAN_PROPERTY_ENERGY] > self.max_properties[HUMAN_PROPERTY_ENERGY] {
                self.properties[HUMAN_PROPERTY_ENERGY] = self.max_properties[HUMAN_PROPERTY_ENERGY];
            }
            let max_e = self.max_properties[HUMAN_PROPERTY_ENERGY];
            let pct = if max_e != 0.0 {
                self.properties[HUMAN_PROPERTY_ENERGY] / max_e * 100.0
            } else {
                0.0
            };
            let mut lives = (pct as i32) as u32;
            if self.alive && lives < 1 {
                lives = 1;
            }
            host.indicator_player_set_lives(lives);
            host.indicator_set_aimed();
        }
        Some(())
    }

    /// `C_player::Death` (`Game.exe` `0x0058f4a0`, RVA `0x18f4a0`, `C_player.cpp:186`).
    pub fn death(&mut self, host: &mut dyn PlayerHost) {
        host.human_death();
    }

    /// `C_player::AI` (`Game.exe` `0x005937b0`, RVA `0x1937b0`, `C_player.cpp:1017`).
    pub fn ai(&mut self, time: u32, host: &mut dyn PlayerHost) {
        if self.car.is_some() {
            self.car_damage_time = -1;
            self.damage_car = None;
        } else if let Some(dmg_car) = self.damage_car.filter(|_| self.car_damage_time > 0) {
            let energy = host.car_show_energy(dmg_car);
            host.indicator_set_car_damage(1.0 - energy);
            self.car_damage_time = self.car_damage_time.wrapping_sub(time as i32);
            if self.car_damage_time <= 0 {
                self.car_damage_time = -1;
                self.damage_car = None;
                host.indicator_remove_flags(INDF_CAR_DAMAGE);
            }
        }

        host.human_ai(time);
        if self.dead {
            return;
        }

        self.fade_target = if host.camera_look_from_eyes() {
            0.0
        } else {
            1.0
        };
        if (self.fade_alpha - self.fade_target).abs() > MRG_ZERO {
            // C++ uses double literal `.003` promoted with `time` then narrowed to float.
            let mut step = (f64::from(time) * 0.003) as f32;
            if self.fade_alpha > self.fade_target {
                step = -step;
            }
            self.fade_alpha = (self.fade_alpha + step).clamp(0.0, 1.0);
            host.set_alpha(self.fade_alpha);
        }

        let values = host.control_values();
        let pressed = host.control_pressed();

        let not_car_railway = self.car.is_none_or(|c| c.actor_type != ACTOR_RAILWAY);
        let not_using_railway = self.using_car.is_none_or(|c| c.actor_type != ACTOR_RAILWAY);
        if !self.controls_locked
            && pressed[CTRL_CAMERA] != 0.0
            && not_car_railway
            && not_using_railway
        {
            host.camera_set_mode(CAMERA_NEXT, true);
            let hide = host.camera_is_inside_view();
            if let Some(frm) = self.frame {
                host.frame_set_on(frm, !hide);
            }
            if let Some(c) = self.car.filter(|c| c.actor_type == ACTOR_CAR) {
                host.car_set_inside_view(c.actor_id, hide);
            }
        }

        if values[CTRL_OBJECTIVES] > 0.25 {
            host.objectives_display();
        }

        if !self.controls_locked {
            if let Some(c) = self.car.filter(|c| c.actor_type == ACTOR_CAR) {
                if c.subtype == ACTORSUB_CAR_EX && self.seat == -1 {
                    host.ai_walk(time, &values, &pressed);
                } else {
                    if !host.is_racing() {
                        if c.speed < 0.5 {
                            host.indicator_add_flags(INDF_ACTION);
                        } else {
                            host.indicator_remove_flags(INDF_ACTION);
                        }
                    }
                    if self.seat == 0 {
                        host.ai_drive(time, &values, &pressed);
                    } else {
                        host.ai_car_fire(time, &values, &pressed);
                    }
                }
            } else {
                host.ai_walk(time, &values, &pressed);
            }
        } else if let Some(c) = self
            .car
            .filter(|c| c.actor_type == ACTOR_CAR && self.seat == 0)
        {
            host.indicator_tachometr_set_gear(c.gear, c.auto_gearing);
            let rpm_ratio = if c.max_rotations != 0.0 {
                c.rotations / c.max_rotations
            } else {
                0.0
            };
            let fuel_ratio = if c.tank_size != 0.0 {
                c.tank_fuel / c.tank_size
            } else {
                0.0
            };
            host.indicator_tachometr_set_values(c.speed, rpm_ratio, fuel_ratio, c.odometer);
            if self.can_car_damage {
                host.indicator_set_car_damage(1.0 - c.car_energy);
            }
        }

        if self.car.is_none()
            && self.using_car.is_none()
            && !self.controls_locked
            && self.look_frame.is_none()
        {
            let (cam_pos, cam_dir) = host.camera_world_pos_dir();
            let pos = cam_pos + cam_dir * 10.0;
            if self.weapon_kind == WEAPON_KIND_FISTS {
                host.pose_null_rotate();
            } else if self.aimed {
                host.pose_set_aimed(pos);
            } else {
                host.pose_set_normal(pos);
            }
        }

        if self.aimed
            && !self.loading_shells
            && !self.fire_held
            && !self.crouching
            && !self.car_free_look
            && host.camera_mode() != CAMERA_CP_SNIPER
        {
            self.aim_time = self.aim_time.wrapping_sub(time as i32);
            if self.aim_time < 0 {
                self.aim_time = 0;
                host.do_aimed(false);
            }
        }
        if self.aimed && self.car.is_none() && !host.can_aimed() {
            self.aim_time = 0;
            host.do_aimed(false);
        }

        if self.recoil > 0.0 {
            let mut d = time as f32 * 0.001;
            if host.camera_mode() == CAMERA_CP_SNIPER {
                d *= 0.05;
            }
            self.recoil = (self.recoil - d).max(0.0);
            host.indicator_player_set_accuracy(self.recoil * 3.0 + 1.0);
            host.camera_set_recoil(self.recoil);
        }

        if self.is_ready()
            && !self.controls_locked
            && (pressed[CTRL_ACTION] > 0.25 || pressed[CTRL_ACTION + CTRL_SECONDARY] > 0.25)
        {
            if let Some(c) = self.car {
                match c.actor_type {
                    ACTOR_CAR => {
                        if c.subtype != ACTORSUB_CAR_EX || self.seat != -1 {
                            host.do_ab_owner_car();
                        }
                    }
                    ACTOR_RAILWAY => {
                        host.do_ab_owner_null();
                    }
                    _ => {}
                }
            } else {
                host.do_ab_owner_null();
            }
        }

        if self.action_state == HUMAN_ACTION_STEAL
            && self.steal_time.wrapping_sub(self.action_time) > 750
            && values[CTRL_ACTION] < 0.25
            && values[CTRL_ACTION + CTRL_SECONDARY] < 0.25
            && (!self.menu_choice || (host.mouse_buttons() & MBUT_LEFT) == 0)
        {
            self.action_state = HUMAN_ACTION_STAND;
            host.indicator_remove_flags(INDF_THIEF);
            self.stealing_car = None;
            self.action_time = -1;
            if let Some(wm) = self.weapon_model {
                host.frame_set_on(wm, true);
            }
            if let Some(wm2) = self.weapon_model2 {
                host.frame_set_on(wm2, true);
            }
            host.stop_3d_sound(self.steal_sound, false, 0.001);
            host.police_car_steal(false, false);
            host.camera_enable_free_look(false, false);
        }
    }

    /// `C_player::Update` (`Game.exe` `0x00594050`, RVA `0x194050`, `C_player.cpp:1175`).
    pub fn update(&mut self, time: u32, host: &mut dyn PlayerHost) {
        host.human_update(time);
    }
}

// ============================================================================
// Section 2: C_grenade (game/actors/C_grenade.cpp — 8 functions)
// ============================================================================

/// Parameters passed to `C_game::NewExplosion` from `C_grenade::AI`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ExplosionRequest {
    pub owner: ActorId,
    pub pos: Vec3,
    pub radius: f32,
    pub power: f32,
    pub flag1: bool,
    pub flag2: bool,
    pub flag3: bool,
    pub sound_id: u32,
}

/// Parameters passed to `C_game::NewFire` from `C_grenade::AI`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FireRequest {
    pub pos: Vec3,
    pub parent_frame: Option<FrameId>,
    pub time: i32,
    pub range: f32,
    pub damage: f32,
    pub flag: bool,
}

/// Host interface for `C_grenade` (bottle base, mission options, materials, explosions, fire, frames).
pub trait GrenadeHost {
    fn bottle_ai(&mut self, time: u32);
    fn bottle_update(&mut self, time: u32);
    fn bottle_game_done(&mut self);
    fn bottle_save_game_get_size(&self) -> i32;
    fn actor_save_game_save(&mut self, buf: &mut SaveBuffer) -> bool;
    fn actor_save_game_load(&mut self, buf: &mut SaveBuffer) -> bool;
    fn bottle_collision(&mut self, params: &mut CollisionParams) -> bool;
    fn bottle_hit(&mut self, params: &mut HitParams) -> bool;

    fn material_grenade_sound(&self, material_id: usize) -> Option<i32>;
    fn active_camera_world_pos(&self) -> Vec3;
    fn options_game_sounds(&self) -> i32;
    fn options_particles(&self) -> i32;
    fn play_material_sound_at(&mut self, pos: Vec3, sound_id: i32);

    fn frame_world_pos(&self, frm: FrameId) -> Vec3;
    fn frame_world_matrix(&self, frm: FrameId) -> Mat4;
    fn frame_unlink_and_release(&mut self, frm: FrameId);
    fn actor_frame(&self, actor_id: ActorId) -> Option<FrameId>;

    fn new_explosion(&mut self, req: ExplosionRequest);
    fn new_small_fires(&mut self, pos: Vec3, count: i32);
    fn create_particle(&mut self, particle_id: i32, pos: Vec3, dir: Vec3, variant: i32);
    fn new_fire(&mut self, req: FireRequest);
    fn invalidate_actor(&mut self, actor_id: ActorId, flag: bool);
    fn remove_temporary_actor(&mut self, actor_id: ActorId);
}

/// Pure-std behavioral model of `C_grenade` (`game/actors/C_grenade.h`, `C_grenade.cpp`).
#[derive(Debug, Clone, PartialEq)]
pub struct GrenadeActor {
    pub actor_id: ActorId,
    pub actor_type: i32,
    pub act_state: i32,
    pub frame: Option<FrameId>,
    pub pos: Vec3,
    pub fall_speed: f32,
    pub bounces: i32,
    pub hit: bool,
    pub hit_material: i32,
    pub hit_actor: Option<ActorId>,

    // C_grenade-specific fields (`C_grenade.h`)
    pub timer: bool,
    pub fuse_time: i32,
    pub impact: bool,
    pub explode: bool,
    pub explosion_radius: f32,
    pub explosion_power: f32,
    pub fire: bool,
    pub fire_time: i32,
    pub fire_range: f32,
    pub fire_damage: f32,
    pub unknown_15c: bool,
}

impl Default for GrenadeActor {
    fn default() -> Self {
        Self::new(0)
    }
}

impl GrenadeActor {
    /// Matches `C_grenade::C_grenade()` (`0x445260`).
    pub fn new(actor_id: ActorId) -> Self {
        Self {
            actor_id,
            actor_type: ACTOR_GRENADE,
            act_state: ACTSTATE_ACTIVE,
            frame: None,
            pos: Vec3::ZERO,
            fall_speed: 0.0,
            bounces: 0,
            hit: false,
            hit_material: 0,
            hit_actor: None,
            timer: false,
            fuse_time: 0,
            impact: false,
            explode: false,
            explosion_radius: 15.0,
            explosion_power: 400.0,
            fire: false,
            fire_time: 5000,
            fire_range: 2.5,
            fire_damage: 50.0,
            unknown_15c: true,
        }
    }

    /// `C_grenade::Update` (`Game.exe` `0x00430a60`, RVA `0x30a60`, `C_grenade.cpp:108`).
    pub fn update(&mut self, time: u32, host: &mut dyn GrenadeHost) {
        host.bottle_update(time);
    }

    /// `C_grenade::AI` (`Game.exe` `0x004452c0`, RVA `0x452c0`, `C_grenade.cpp:38`).
    pub fn ai(&mut self, time: u32, host: &mut dyn GrenadeHost) {
        host.bottle_ai(time);
        if self.hit {
            if let Some(grenade_sound) = usize::try_from(self.hit_material)
                .ok()
                .and_then(|idx| host.material_grenade_sound(idx))
            {
                let d = host.active_camera_world_pos() - self.pos;
                if host.options_game_sounds() >= OPTION_HIGH
                    && d.x * d.x + d.y * d.y + d.z * d.z < GRENADE_SOUND_DIST_SQ
                {
                    host.play_material_sound_at(self.pos, grenade_sound);
                }
            }
        }

        let mut go_off = false;
        if self.timer {
            self.fuse_time = self.fuse_time.wrapping_sub(time as i32);
            if self.fuse_time < 0 {
                go_off = true;
            }
        }
        if self.impact {
            go_off = self.bounces > 0;
        }
        if self.fall_speed > GRENADE_FALL_SPEED_LIMIT {
            host.remove_temporary_actor(self.actor_id);
            return;
        }
        if !go_off {
            return;
        }

        let world_pos = match self.frame {
            Some(frm) => host.frame_world_pos(frm),
            None => self.pos,
        };
        if self.explode {
            host.new_explosion(ExplosionRequest {
                owner: self.actor_id,
                pos: world_pos,
                radius: self.explosion_radius,
                power: self.explosion_power,
                flag1: true,
                flag2: false,
                flag3: true,
                sound_id: SOUND_EXPLOSION,
            });
        }
        if self.fire {
            let mut p = world_pos;
            if host.options_particles() >= OPTION_HIGH {
                host.new_small_fires(p, 4);
                host.create_particle(PARTICLE_GRENADE_FIRE, p, Vec3::UNIT_Z, 0);
            }
            let mut attach_frm = None;
            if let Some(frm) = self.hit_actor.and_then(|act| host.actor_frame(act)) {
                let inv = host.frame_world_matrix(frm).invert();
                p = p.transform(&inv);
                attach_frm = Some(frm);
            }
            host.new_fire(FireRequest {
                pos: p,
                parent_frame: attach_frm,
                time: self.fire_time,
                range: self.fire_range,
                damage: self.fire_damage,
                flag: true,
            });
        }
        host.invalidate_actor(self.actor_id, false);
        host.remove_temporary_actor(self.actor_id);
    }

    /// `C_grenade::GameDone` (`Game.exe` `0x00445650`, RVA `0x45650`, `C_grenade.cpp:127`).
    pub fn game_done(&mut self, host: &mut dyn GrenadeHost) {
        host.bottle_game_done();
        if let Some(frm) = self.frame {
            host.frame_unlink_and_release(frm);
        }
    }

    /// `C_grenade::SaveGameGetSize` (`Game.exe` `0x00445670`, RVA `0x45670`, `C_grenade.cpp:135`).
    pub fn save_game_get_size(&self, host: &dyn GrenadeHost) -> i32 {
        host.bottle_save_game_get_size() + GRENADE_SAVEGAME_SIZE as i32
    }

    /// `C_grenade::SaveGameSave` (`Game.exe` `0x00445680`, RVA `0x45680`, `C_grenade.cpp:141`).
    ///
    /// Preserves exact VC6 behavior: chains to `C_actor::SaveGameSave` (skipping `C_bottle`'s body)
    /// then appends the 0x1d-byte packed `S_grenade_savegame`.
    pub fn save_game_save(&self, buf: &mut SaveBuffer, host: &mut dyn GrenadeHost) -> bool {
        if !host.actor_save_game_save(buf) {
            return false;
        }
        buf.write_u8(GRENADE_SAVEGAME_VERSION);
        buf.write_bool(self.timer);
        buf.write_i32(self.fuse_time);
        buf.write_bool(self.impact);
        buf.write_bool(self.explode);
        buf.write_f32(self.explosion_radius);
        buf.write_f32(self.explosion_power);
        buf.write_bool(self.fire);
        buf.write_i32(self.fire_time);
        buf.write_f32(self.fire_range);
        buf.write_f32(self.fire_damage);
        true
    }

    /// `C_grenade::SaveGameLoad` (`Game.exe` `0x00445710`, RVA `0x45710`, `C_grenade.cpp:162`).
    pub fn save_game_load(&mut self, buf: &mut SaveBuffer, host: &mut dyn GrenadeHost) -> bool {
        self.save_game_load_inner(buf, host).is_some()
    }

    fn save_game_load_inner(&mut self, buf: &mut SaveBuffer, host: &mut dyn GrenadeHost) -> Option<()> {
        if !host.actor_save_game_load(buf) || buf.remaining() < GRENADE_SAVEGAME_SIZE {
            return None;
        }
        let saved_pos = buf.pos;
        let version = buf.read_u8()?;
        if version != GRENADE_SAVEGAME_VERSION {
            buf.pos = saved_pos;
            return None;
        }
        self.timer = buf.read_bool()?;
        self.fuse_time = buf.read_i32()?;
        self.impact = buf.read_bool()?;
        self.explode = buf.read_bool()?;
        self.explosion_radius = buf.read_f32()?;
        self.explosion_power = buf.read_f32()?;
        self.fire = buf.read_bool()?;
        self.fire_time = buf.read_i32()?;
        self.fire_range = buf.read_f32()?;
        self.fire_damage = buf.read_f32()?;
        Some(())
    }

    /// `C_grenade::Collision` (`Game.exe` `0x004457a0`, RVA `0x457a0`, `C_grenade.cpp:184`).
    pub fn collision(&mut self, params: &mut CollisionParams, host: &mut dyn GrenadeHost) -> bool {
        if self.impact {
            self.bounces += 1;
        }
        if self.act_state == ACTSTATE_NONE {
            return false;
        }
        host.bottle_collision(params)
    }

    /// `C_grenade::Hit` (`Game.exe` `0x004457d0`, RVA `0x457d0`, `C_grenade.cpp:195`).
    pub fn hit(&mut self, params: &mut HitParams, host: &mut dyn GrenadeHost) -> bool {
        if self.impact {
            self.bounces += 1;
        }
        if self.act_state != ACTSTATE_NONE {
            let _ = host.bottle_hit(params);
        }
        true
    }
}

// ============================================================================
// Section 3: C_bridge (game/actors/C_bridge.cpp — 7 functions)
// ============================================================================

/// A node of a steamship route matching `G_ParnikUzel` (`C_bridge.h`).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct ParnikNode {
    pub pos: Vec3,
    pub dir: Vec3,
}

/// Runtime steamship state matching `S_parnik` (`C_bridge.h`).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct ParnikShip {
    pub route: i32,
    pub node: i32,
    pub last_node: i32,
    pub pos: f32,
    pub model: Option<FrameId>,
    pub speed: f32,
    pub leonardo: Option<FrameId>,
    pub kate: Option<FrameId>,
    pub sound: Option<SoundId>,
}

/// Leaf collision volume binding matching `C_bridge::S_BridgeCol` (`C_bridge.h`).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct BridgeCol {
    pub vol_id: CollId,
    pub vol_type: u32,
    pub matrix: Mat4,
    pub inv_matrix: Mat4,
}

/// Level collision volume record mutated by `C_bridge::GameInit` and `C_bridge::Update`.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct LevelVolume {
    pub vol_id: CollId,
    pub flags: u32,
    pub matrix: Mat4,
    pub inv_matrix: Mat4,
}

/// Dynamic collision box created for `watercity.nadparnik1/2` (`tDynamicCollObject`).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct BridgeDynamicColl {
    pub coll_id: CollId,
    pub coll_type: u32,
    pub flags: u32,
    pub owner: ActorId,
    pub frame: FrameId,
    pub bsphere: BSphere,
    pub bbox: BBox,
    pub matrix: Mat4,
    pub inv_matrix: Mat4,
}

/// Shared global bridge / steamship state (mirrors `uzly`, `uzlyDist`, `parnik`,
/// `bridgeNeedUp`, `bridgeIsUp`, `bridgeObsazen`, `mostObsazen` in `C_bridge.cpp`).
#[derive(Debug, Clone, PartialEq)]
pub struct BridgeWorldState {
    pub uzly: [[ParnikNode; PARNIK_NODES]; PARNIK_ROUTES],
    pub uzly_dist: [[f32; PARNIK_NODES]; PARNIK_ROUTES],
    pub parnik: [ParnikShip; PARNIKS],
    pub bridge_need_up: [i32; 2],
    pub bridge_is_up: [i32; 2],
    pub bridge_obsazen: [i32; 2],
    pub most_obsazen: [i32; 3],
}

impl Default for BridgeWorldState {
    fn default() -> Self {
        Self::new()
    }
}

impl BridgeWorldState {
    pub fn new() -> Self {
        Self {
            uzly: [[ParnikNode::default(); PARNIK_NODES]; PARNIK_ROUTES],
            uzly_dist: [[1.0; PARNIK_NODES]; PARNIK_ROUTES],
            parnik: [ParnikShip::default(); PARNIKS],
            bridge_need_up: [0; 2],
            bridge_is_up: [0; 2],
            bridge_obsazen: [0; 2],
            most_obsazen: [0; 3],
        }
    }
}

/// Sound creation descriptor used by `C_bridge::GameInit`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BridgeSoundDesc {
    pub sound_type: u32,
    pub parent: Option<FrameId>,
    pub pos: Vec3,
    pub out_vol: f32,
    pub volume: f32,
    pub range_min: f32,
    pub range_max: f32,
}

/// Host interface for `C_bridge` scene frames, sounds, collisions, traffic, and `parnik.def`.
pub trait BridgeHost {
    fn actor_init(&mut self, frm: Option<FrameId>) -> bool;
    fn actor_game_init(&mut self);
    fn set_act_state(&mut self, state: i32);

    fn frame_name(&self, frm: FrameId) -> String;
    fn frame_parent(&self, frm: FrameId) -> Option<FrameId>;
    fn find_child_frame(&self, parent: FrameId, name: &str, flags: u32) -> Option<FrameId>;
    fn scene_find_frame(&self, name: &str, flags: u32) -> Option<FrameId>;
    fn scene_primary_sector(&self) -> Option<FrameId>;

    fn frame_pos(&self, frm: FrameId) -> Vec3;
    fn frame_world_matrix(&self, frm: FrameId) -> Mat4;
    fn frame_dummy_bbox(&self, frm: FrameId) -> BBox;
    fn frame_set_pos(&mut self, frm: FrameId, pos: Vec3);
    fn frame_set_dir(&mut self, frm: FrameId, dir: Vec3, roll: f32);
    fn frame_set_on(&mut self, frm: FrameId, on: bool);
    fn frame_update(&mut self, frm: FrameId);

    fn find_colls_by_frame(&mut self, frm: FrameId) -> Vec<LevelVolume>;
    fn set_volume_moving_flag(&mut self, vol_id: CollId, flag: u32);
    fn update_volume_matrices(&mut self, vol_id: CollId, matrix: Mat4, inv_matrix: Mat4);

    fn create_sound(&mut self, desc: BridgeSoundDesc) -> SoundId;
    fn sound_set_on(&mut self, snd: SoundId, on: bool, immediate: bool);
    fn sound_construct(&mut self, snd: SoundId, table_id: u32);
    fn sound_set_loop(&mut self, snd: SoundId, looping: bool);
    fn sound_is_playing(&self, snd: SoundId, flag: bool) -> bool;

    fn create_steamship_model(
        &mut self,
        model_file: &str,
        name: &str,
        parent: Option<FrameId>,
    ) -> FrameId;
    fn create_nadparnik_coll(&mut self, coll: BridgeDynamicColl) -> CollId;
    fn dyn_insert(&mut self, coll_id: CollId);
    fn dyn_erase(&mut self, coll_id: CollId);

    fn get_bridge_car_count(&self, bridge_actor: ActorId) -> i32;
    fn read_parnik_def(&self) -> Option<Vec<u8>>;
    fn rnd(&mut self, max: i32) -> i32;

    fn player_set_energy_zero(&mut self, player_id: ActorId);
    fn actor_hit(&mut self, target: ActorId, params: HitParams);
}

/// Pure-std behavioral model of `C_bridge` (`game/actors/C_bridge.h`, `C_bridge.cpp`).
#[derive(Debug, Clone, PartialEq)]
pub struct BridgeActor {
    pub actor_id: ActorId,
    pub actor_type: i32,
    pub act_state: i32,
    pub frame: Option<FrameId>,
    pub other_frame: Option<FrameId>,
    pub colls: Vec<BridgeCol>,
    pub other_colls: Vec<BridgeCol>,
    pub sound: Option<SoundId>,
    pub signal_sound: Option<SoundId>,
    pub lights: [Option<FrameId>; 6],
    pub nadparnik_coll: Option<CollId>,
    pub nadparnik_matrix: Mat4,
    pub nadparnik_inv_matrix: Mat4,
    pub phase: i32,
    pub shut: bool,
    pub index: i32,
    pub state: i32,
    pub angle: f32,
    pub last_angle: f32,
    pub timer: i32,
    pub blink_timer: i32,
    pub blink: bool,
    pub wait_time: u32,
    pub down_time: i32,
    pub signal_time: i32,
    pub raise_time: i32,
    pub up_time: i32,
    pub lower_time: i32,
    pub reverse: bool,
    pub max_angle: f32,
    pub sound_raise: u32,
    pub sound_up: u32,
    pub sound_lower: u32,
    pub sound_down: u32,
    pub sound_start: u32,
    pub sound_signal: u32,
}

impl Default for BridgeActor {
    fn default() -> Self {
        Self::new(0)
    }
}

impl BridgeActor {
    /// Matches `C_bridge::C_bridge()` (`0x567d10`).
    pub fn new(actor_id: ActorId) -> Self {
        Self {
            actor_id,
            actor_type: ACTOR_BRIDGE,
            act_state: ACTSTATE_ACTIVE,
            frame: None,
            other_frame: None,
            colls: Vec::new(),
            other_colls: Vec::new(),
            sound: None,
            signal_sound: None,
            lights: [None; 6],
            nadparnik_coll: None,
            nadparnik_matrix: Mat4::IDENTITY,
            nadparnik_inv_matrix: Mat4::IDENTITY,
            phase: 7,
            shut: false,
            index: 0,
            state: BRIDGE_DOWN,
            angle: 0.0,
            last_angle: 0.0,
            timer: 0,
            blink_timer: 0,
            blink: false,
            wait_time: 0,
            down_time: 120_000,
            signal_time: 4_000,
            raise_time: 30_000,
            up_time: 10_000,
            lower_time: 20_000,
            reverse: false,
            max_angle: 50.0 * PI / 180.0,
            sound_raise: SOUND_BRIDGE_RAISE,
            sound_up: SOUND_BRIDGE_UP,
            sound_lower: SOUND_BRIDGE_LOWER,
            sound_down: SOUND_BRIDGE_DOWN,
            sound_start: SOUND_BRIDGE_START,
            sound_signal: SOUND_BRIDGE_SIGNAL,
        }
    }

    /// `C_bridge::Init` (`Game.exe` `0x00567e70`, RVA `0x167e70`, `C_bridge.cpp:88`).
    pub fn init(
        &mut self,
        frm: Option<FrameId>,
        world: &mut BridgeWorldState,
        host: &mut dyn BridgeHost,
    ) -> bool {
        if !host.actor_init(frm) {
            return false;
        }
        let Some(frm_id) = frm else {
            return false;
        };
        self.frame = Some(frm_id);
        self.timer = 0;
        self.blink_timer = 0;

        let orig_name = host.frame_name(frm_id);
        let mut sibling_bytes = orig_name.as_bytes().to_vec();
        if let Some(last) = sibling_bytes.last_mut() {
            *last = last.wrapping_add(1);
        }
        let sibling_name = String::from_utf8_lossy(&sibling_bytes).into_owned();
        let Some(parent) = host.frame_parent(frm_id) else {
            return false;
        };
        self.other_frame = host.find_child_frame(parent, &sibling_name, ENUMF_ALL);
        if self.other_frame.is_none() {
            return false;
        }

        self.index = if orig_name.starts_with('L') { 0 } else { 1 };
        if self.index != 0 {
            for ship in &mut world.parnik {
                ship.route = PARNIK_NO_ROUTE;
            }
            // Exact VC6 parity: clears only the first two slots of `mostObsazen`.
            world.most_obsazen[0] = 0;
            world.most_obsazen[1] = 0;
            world.bridge_is_up = [0; 2];
            world.bridge_obsazen = [0; 2];
            world.bridge_need_up = [0; 2];
        }
        true
    }

    /// `C_bridge::AI` (`Game.exe` `0x00567fb0`, RVA `0x167fb0`, `C_bridge.cpp:122`).
    pub fn ai(&mut self, time: u32, world: &mut BridgeWorldState, host: &mut dyn BridgeHost) {
        if time >= self.wait_time {
            self.wait_time = 0;
        } else {
            self.wait_time -= time;
        }
        if self.wait_time != 0 {
            return;
        }
        let idx = if self.index == 0 { 0 } else { 1 };
        match self.state {
            BRIDGE_SIGNAL => {
                world.bridge_is_up[idx] = 0;
                self.timer = self.timer.wrapping_sub(time as i32);
                if self.timer < 0 || self.shut {
                    if host.get_bridge_car_count(self.actor_id) <= 0 && !self.shut {
                        self.state = BRIDGE_START;
                        if let Some(snd) = self.sound {
                            host.sound_set_on(snd, false, true);
                            host.sound_construct(snd, self.sound_start);
                            host.sound_set_loop(snd, false);
                            host.sound_set_on(snd, true, true);
                        }
                    } else {
                        self.timer = 1000;
                    }
                }
            }
            BRIDGE_START => {
                world.bridge_is_up[idx] = 0;
                self.timer = 0;
                let playing = self
                    .sound
                    .is_some_and(|snd| host.sound_is_playing(snd, false));
                if !playing || self.shut {
                    self.state = BRIDGE_RAISING;
                    self.timer = self.raise_time;
                    self.angle = (1.0 - self.timer as f32 / self.raise_time as f32) * self.max_angle;
                    if let Some(snd) = self.sound {
                        host.sound_set_on(snd, false, true);
                        host.sound_construct(snd, self.sound_raise);
                        host.sound_set_loop(snd, true);
                        host.sound_set_on(snd, true, false);
                    }
                    if let Some(coll_id) = self.nadparnik_coll {
                        host.dyn_insert(coll_id);
                    }
                }
            }
            BRIDGE_RAISING => {
                world.bridge_is_up[idx] = 0;
                self.timer = self.timer.wrapping_sub(time as i32);
                if self.timer > 0 && !self.shut {
                    self.angle = (1.0 - self.timer as f32 / self.raise_time as f32) * self.max_angle;
                } else {
                    self.timer = self.timer.wrapping_add(self.up_time);
                    self.state = BRIDGE_UP;
                    self.angle = self.max_angle;
                    if let Some(snd) = self.sound {
                        host.sound_set_on(snd, false, true);
                        host.sound_construct(snd, self.sound_up);
                        host.sound_set_loop(snd, false);
                        host.sound_set_on(snd, true, false);
                    }
                }
            }
            BRIDGE_UP => {
                world.bridge_is_up[idx] = 1;
                self.timer = self.timer.wrapping_sub(time as i32);
                if self.timer < 0 || self.shut {
                    if world.bridge_need_up[idx] == 0 {
                        self.timer = self.timer.wrapping_add(self.lower_time);
                        self.state = BRIDGE_LOWERING;
                        self.angle = self.timer as f32 * self.max_angle / self.lower_time as f32;
                        if let Some(snd) = self.sound {
                            host.sound_set_on(snd, false, true);
                            host.sound_construct(snd, self.sound_lower);
                            host.sound_set_loop(snd, true);
                            host.sound_set_on(snd, true, false);
                        }
                    } else {
                        self.timer = 0;
                    }
                }
            }
            BRIDGE_LOWERING => {
                world.bridge_is_up[idx] = 0;
                self.timer = self.timer.wrapping_sub(time as i32);
                if self.timer > 0 && !self.shut {
                    self.angle = self.timer as f32 * self.max_angle / self.lower_time as f32;
                } else {
                    self.timer = self.timer.wrapping_add(self.down_time);
                    self.state = BRIDGE_DOWN;
                    self.angle = 0.0;
                    if let Some(snd) = self.sound {
                        host.sound_set_on(snd, false, true);
                        host.sound_construct(snd, self.sound_down);
                        host.sound_set_loop(snd, false);
                        host.sound_set_on(snd, true, false);
                    }
                    if let Some(sig) = self.signal_sound {
                        host.sound_set_on(sig, false, false);
                    }
                    self.phase = 7;
                    if let Some(coll_id) = self.nadparnik_coll {
                        host.dyn_erase(coll_id);
                    }
                }
            }
            _ => {
                world.bridge_is_up[idx] = 0;
                if !self.shut {
                    self.timer = self.timer.wrapping_sub(time as i32);
                    if world.bridge_need_up[idx] != 0 {
                        self.timer = self.signal_time;
                        self.blink_timer = 600;
                        self.state = BRIDGE_SIGNAL;
                        if let Some(sig) = self.signal_sound {
                            host.sound_set_on(sig, false, true);
                            host.sound_construct(sig, self.sound_signal);
                            host.sound_set_loop(sig, true);
                            host.sound_set_on(sig, true, false);
                        }
                        self.phase = 1;
                    }
                }
            }
        }

        if self.last_angle != self.angle {
            if let (Some(frm), Some(other)) = (self.frame, self.other_frame) {
                if self.reverse {
                    host.frame_set_dir(frm, Vec3::UNIT_Z, self.angle);
                    host.frame_set_dir(other, Vec3::UNIT_Z, -self.angle);
                } else {
                    host.frame_set_dir(frm, Vec3::UNIT_Z, -self.angle);
                    host.frame_set_dir(other, Vec3::UNIT_Z, self.angle);
                }
                host.frame_update(frm);
                host.frame_update(other);
            }
            self.last_angle = self.angle;
        }
    }

    /// `C_bridge::Update` (`Game.exe` `0x00568540`, RVA `0x168540`, `C_bridge.cpp:260`).
    pub fn update(&mut self, time: u32, world: &mut BridgeWorldState, host: &mut dyn BridgeHost) {
        if let Some(frm) = self.frame {
            let wm = host.frame_world_matrix(frm);
            let inv = wm.invert();
            for c in &self.colls {
                if c.vol_type == VOLTYPE_XTOBB || c.vol_type == VOLTYPE_OBB {
                    let new_inv = inv.mul_mat(&c.inv_matrix);
                    let new_mat = c.matrix.mul_mat(&wm);
                    host.update_volume_matrices(c.vol_id, new_mat, new_inv);
                }
            }
        }
        if let Some(other) = self.other_frame {
            let wm = host.frame_world_matrix(other);
            let inv = wm.invert();
            for oc in &self.other_colls {
                if oc.vol_type == VOLTYPE_XTOBB || oc.vol_type == VOLTYPE_OBB {
                    let new_inv = inv.mul_mat(&oc.inv_matrix);
                    let new_mat = oc.matrix.mul_mat(&wm);
                    host.update_volume_matrices(oc.vol_id, new_mat, new_inv);
                }
            }
        }

        if self.blink_timer != 0 {
            self.blink_timer = self.blink_timer.wrapping_sub(time as i32);
            if self.blink_timer <= 0 {
                if self.state == BRIDGE_DOWN {
                    self.blink_timer = 0;
                    for light in self.lights.into_iter().flatten() {
                        host.frame_set_on(light, false);
                    }
                } else {
                    self.blink_timer += 600;
                    if self.blink_timer == 0 {
                        self.blink_timer = 1;
                    }
                    self.blink = !self.blink;
                    for light in self.lights[0..3].iter().flatten() {
                        host.frame_set_on(*light, !self.blink);
                    }
                    for light in self.lights[3..6].iter().flatten() {
                        host.frame_set_on(*light, self.blink);
                    }
                }
            }
        }

        if self.index == 0 {
            return;
        }

        let dt = time as f32 * 0.001;
        let need_up = world.bridge_need_up;
        world.bridge_need_up = [0; 2];

        for i in 0..PARNIKS {
            let mut node = world.parnik[i].node as usize;
            world.parnik[i].last_node = node as i32;
            let route = world.parnik[i].route as usize;
            if route >= PARNIK_ROUTES || node >= PARNIK_NODES - 1 {
                continue;
            }
            let mut speed = world.parnik[i].speed;
            let step = speed / world.uzly_dist[route][node];
            let mut pos = world.parnik[i].pos + dt * step;
            if pos > 1.0 {
                pos = (pos - 1.0) / step;
                node += 1;
                if node >= PARNIK_NODES - 1 {
                    node = 0;
                    pos = 0.0;
                    world.parnik[i].route = if i != 0 {
                        host.rnd(2) + 2
                    } else {
                        host.rnd(2)
                    };
                    world.parnik[i].speed = 5.0;
                    speed = 5.0;
                }
                pos = speed / world.uzly_dist[route][node] * pos;
            }
            world.parnik[i].node = node as i32;
            world.parnik[i].pos = pos;

            let where_pos = node as f32 + pos;
            let mut stop = self.wait_time != 0;
            let ship_slot = (i + 1) as i32;
            if world.bridge_obsazen[0] == ship_slot {
                world.bridge_obsazen[0] = 0;
            }
            if world.bridge_obsazen[1] == ship_slot {
                world.bridge_obsazen[1] = 0;
            }
            for slot in &mut world.most_obsazen {
                if *slot == ship_slot {
                    *slot = 0;
                }
            }

            let mut need: i32 = 0xffff;
            match route {
                0 => {
                    if where_pos > 0.72 && where_pos < 1.3 {
                        world.bridge_need_up[0] |= 1 << i;
                        need = 0;
                    }
                    if where_pos > 0.92 && where_pos < 1.0 && world.bridge_is_up[0] == 0 {
                        stop = true;
                    }
                    if where_pos > 0.6 {
                        if where_pos < 1.2 && world.bridge_obsazen[0] != 0 {
                            stop = true;
                        }
                        if where_pos < 2.0 && world.bridge_obsazen[0] == 0 {
                            world.bridge_obsazen[0] = ship_slot;
                        }
                    }
                    if where_pos > 4.0 {
                        if where_pos < 4.5 && world.most_obsazen[0] != 0 {
                            stop = true;
                        }
                        if where_pos < 5.0 && world.most_obsazen[0] == 0 {
                            world.most_obsazen[0] = ship_slot;
                        }
                    }
                }
                1 => {
                    if where_pos > 4.0 && where_pos < 5.2 {
                        world.bridge_need_up[0] |= 1 << i;
                        need = 0;
                    }
                    if where_pos > 4.79 && where_pos < 5.0 && world.bridge_is_up[0] == 0 {
                        stop = true;
                    }
                    if where_pos > 4.0 {
                        if where_pos < 5.0 && world.bridge_obsazen[0] != 0 {
                            stop = true;
                        }
                        if where_pos < 5.3 && world.bridge_obsazen[0] == 0 {
                            world.bridge_obsazen[0] = ship_slot;
                        }
                    }
                }
                2 => {
                    if where_pos > 4.4 && where_pos < 5.2 {
                        world.bridge_need_up[1] |= 1 << i;
                        need = 1;
                    }
                    if where_pos > 4.85 && where_pos < 5.0 && world.bridge_is_up[1] == 0 {
                        stop = true;
                    }
                    if where_pos > 4.2 {
                        if where_pos < 5.2 && world.bridge_obsazen[1] != 0 {
                            stop = true;
                        }
                        if where_pos < 5.4 && world.bridge_obsazen[1] == 0 {
                            world.bridge_obsazen[1] = ship_slot;
                        }
                    }
                    if where_pos > 0.5 {
                        if where_pos < 1.0 && world.most_obsazen[0] != 0 {
                            stop = true;
                        }
                        if where_pos < 1.5 && world.most_obsazen[0] == 0 {
                            world.most_obsazen[0] = ship_slot;
                        }
                    }
                }
                3 => {
                    if where_pos > 0.3 && where_pos < 1.3 {
                        world.bridge_need_up[1] |= 1 << i;
                        need = 1;
                    }
                    if where_pos > 0.75 && where_pos < 1.0 && world.bridge_is_up[1] == 0 {
                        stop = true;
                    }
                    if where_pos > 0.3 {
                        if where_pos < 1.2 && world.bridge_obsazen[1] != 0 {
                            stop = true;
                        }
                        if where_pos < 2.0 && world.bridge_obsazen[1] == 0 {
                            world.bridge_obsazen[1] = ship_slot;
                        }
                    }
                    if where_pos > 4.0 {
                        if where_pos < 5.0 && world.most_obsazen[0] != 0 {
                            stop = true;
                        }
                        if where_pos < 5.5 && world.most_obsazen[0] == 0 {
                            world.most_obsazen[0] = ship_slot;
                        }
                    }
                }
                _ => {}
            }

            if (need as u32) < 2 && need_up[need as usize] == 0 {
                if let Some(snd) = world.parnik[i].sound {
                    host.sound_set_on(snd, false, true);
                    host.sound_construct(snd, SOUND_PARNIK_HORN);
                    host.sound_set_loop(snd, false);
                    host.sound_set_on(snd, true, true);
                }
            }

            if stop {
                speed = (speed - dt).max(0.0);
            } else {
                speed = (speed + dt).min(5.0);
            }
            world.parnik[i].speed = speed;

            let len = world.uzly_dist[route][node];
            let p0 = world.uzly[route][node].pos;
            let p1 = world.uzly[route][node + 1].pos;
            let d0 = world.uzly[route][node].dir;
            let d1 = world.uzly[route][node + 1].dir;

            let pt = eval_hermite(p0, p1, d0, d1, len, pos);
            let pt2 = eval_hermite(p0, p1, d0, d1, len, pos + 0.01);
            let mut dir = pt2 - pt;
            dir.normalize();
            if let Some(model) = world.parnik[i].model {
                host.frame_set_pos(model, pt - dir * 30.0);
                host.frame_set_dir(model, dir, 0.0);
                host.frame_update(model);
            }
        }
    }

    /// `C_bridge::GameInit` (`Game.exe` `0x00569510`, RVA `0x169510`, `C_bridge.cpp:538`).
    pub fn game_init(&mut self, world: &mut BridgeWorldState, host: &mut dyn BridgeHost) {
        host.actor_game_init();
        self.blink_timer = 1;
        self.blink = false;
        self.timer = self.down_time;
        self.state = BRIDGE_DOWN;
        self.angle = 0.0;
        self.last_angle = -1.0;
        self.act_state = ACTSTATE_ACTIVE;
        host.set_act_state(ACTSTATE_ACTIVE);
        self.wait_time = 0;
        self.shut = false;

        if self.down_time == 0 {
            self.down_time = 1;
        }
        if self.up_time == 0 {
            self.up_time = 1;
        }
        if self.lower_time == 0 {
            self.lower_time = 1;
        }
        if self.raise_time == 0 {
            self.raise_time = 1;
        }

        let (Some(frm), Some(other)) = (self.frame, self.other_frame) else {
            return;
        };

        host.frame_set_dir(frm, Vec3::UNIT_Z, self.angle);
        host.frame_set_dir(other, Vec3::UNIT_Z, -self.angle);
        host.frame_update(frm);
        host.frame_update(other);

        self.colls.clear();
        self.other_colls.clear();

        let leaf_matrix = host.frame_world_matrix(frm);
        let leaf_inv = leaf_matrix.invert();
        for vol in host.find_colls_by_frame(frm) {
            let vol_type = vol.flags & 0xff;
            let (mat, inv) = if vol_type == VOLTYPE_XTOBB || vol_type == VOLTYPE_OBB {
                (vol.matrix.mul_mat(&leaf_inv), leaf_matrix.mul_mat(&vol.inv_matrix))
            } else {
                (Mat4::IDENTITY, Mat4::IDENTITY)
            };
            host.set_volume_moving_flag(vol.vol_id, COLLHF_MOVING);
            self.colls.push(BridgeCol {
                vol_id: vol.vol_id,
                vol_type,
                matrix: mat,
                inv_matrix: inv,
            });
        }

        let other_matrix = host.frame_world_matrix(other);
        let other_inv = other_matrix.invert();
        for vol in host.find_colls_by_frame(other) {
            let vol_type = vol.flags & 0xff;
            let (mat, inv) = if vol_type == VOLTYPE_XTOBB || vol_type == VOLTYPE_OBB {
                (vol.matrix.mul_mat(&other_inv), other_matrix.mul_mat(&vol.inv_matrix))
            } else {
                (Mat4::IDENTITY, Mat4::IDENTITY)
            };
            host.set_volume_moving_flag(vol.vol_id, COLLHF_MOVING);
            self.other_colls.push(BridgeCol {
                vol_id: vol.vol_id,
                vol_type,
                matrix: mat,
                inv_matrix: inv,
            });
        }

        let parent = host.frame_parent(frm);
        let pos_a = host.frame_pos(frm);
        let pos_b = host.frame_pos(other);
        let sound_id = host.create_sound(BridgeSoundDesc {
            sound_type: I3DSOUND_AMBIENT,
            parent,
            pos: (pos_a + pos_b) * 0.5,
            out_vol: 0.0,
            volume: 1.0,
            range_min: 20.0,
            range_max: 50.0,
        });
        host.sound_set_on(sound_id, false, false);
        self.sound = Some(sound_id);

        let sig_id = host.create_sound(BridgeSoundDesc {
            sound_type: I3DSOUND_AMBIENT,
            parent,
            pos: (pos_b + pos_a) * 0.5,
            out_vol: 0.0,
            volume: 1.0,
            range_min: 20.0,
            range_max: 50.0,
        });
        host.sound_set_on(sig_id, false, false);
        self.signal_sound = Some(sig_id);

        let frm_name = host.frame_name(frm);
        let (light_names, over_name) = if frm_name.starts_with('L') {
            (
                [
                    "watercity.RED11",
                    "watercity.RED10",
                    "watercity.RED8",
                    "watercity.RED9",
                    "watercity.RED7",
                    "watercity.RED12",
                ],
                "watercity.nadparnik1",
            )
        } else {
            (
                [
                    "watercity.RED5",
                    "watercity.RED4",
                    "watercity.RED2",
                    "watercity.RED3",
                    "watercity.RED1",
                    "watercity.RED6",
                ],
                "watercity.nadparnik2",
            )
        };
        for (slot, name) in self.lights.iter_mut().zip(light_names.iter()) {
            *slot = host.scene_find_frame(name, ENUMF_VISUAL);
        }
        let over = host.scene_find_frame(over_name, ENUMF_DUMMY);
        self.phase = 7;

        if let Some(over_frm) = over {
            let bbox = host.frame_dummy_bbox(over_frm);
            let mat = host.frame_world_matrix(over_frm);
            let inv = mat.invert();
            self.nadparnik_matrix = mat;
            self.nadparnik_inv_matrix = inv;
            let coll_id = host.create_nadparnik_coll(BridgeDynamicColl {
                coll_id: 0,
                coll_type: DYNCOLL_OBB,
                flags: DYNCOLLF_TRACK,
                owner: self.actor_id,
                frame: over_frm,
                bsphere: BSphere {
                    pos: host.frame_pos(over_frm),
                    radius: (bbox.max - bbox.min).magnitude(),
                },
                bbox,
                matrix: mat,
                inv_matrix: inv,
            });
            self.nadparnik_coll = Some(coll_id);
        } else {
            self.nadparnik_coll = None;
        }

        if self.index != 0 {
            parse_parnik_def_into(host.read_parnik_def().as_deref(), &mut world.uzly);
            for (route_nodes, route_dists) in world.uzly.iter().zip(world.uzly_dist.iter_mut()) {
                for j in 0..(PARNIK_NODES - 1) {
                    route_dists[j] = (route_nodes[j + 1].pos - route_nodes[j].pos).magnitude() + 1.0;
                }
            }
            let primary_sector = host.scene_primary_sector();
            for (j, ship) in world.parnik.iter_mut().enumerate() {
                ship.node = host.rnd((PARNIK_NODES - 1) as i32);
                ship.last_node = 0;
                ship.pos = 0.0;
                ship.route = if j != 0 { 2 } else { 0 };
                ship.speed = 5.0;
                let model =
                    host.create_steamship_model("lodriver.i3d", "most_parnik", primary_sector);
                host.frame_set_on(model, true);
                host.frame_update(model);
                ship.model = Some(model);
                ship.leonardo = None;
                ship.kate = None;
                let ship_snd = host.create_sound(BridgeSoundDesc {
                    sound_type: I3DSOUND_POINT,
                    parent: Some(model),
                    pos: Vec3::ZERO,
                    out_vol: 0.0,
                    volume: 1.0,
                    range_min: 20.0,
                    range_max: 50.0,
                });
                host.sound_set_on(ship_snd, false, false);
                ship.sound = Some(ship_snd);
            }
            world.most_obsazen[0] = 0;
            world.most_obsazen[1] = 0;
            world.bridge_is_up = [0; 2];
            world.bridge_obsazen = [0; 2];
            world.bridge_need_up = [0; 2];

            for _ in 0..60 {
                self.ai(1000, world, host);
                self.update(1000, world, host);
            }
        }
    }

    /// `C_bridge::LoadData` (`Game.exe` `0x0056a6b0`, RVA `0x16a6b0`, `C_bridge.cpp:794`).
    pub fn load_data(&self, world: &mut BridgeWorldState, host: &dyn BridgeHost) -> bool {
        parse_parnik_def_into(host.read_parnik_def().as_deref(), &mut world.uzly);
        true
    }

    /// `C_bridge::SaveGameSave` (`Game.exe` `0x0056a790`, RVA `0x16a790`, `C_bridge.cpp:825`).
    ///
    /// Exact VC6 parity: writes `state` and `timer` (8 bytes) at the current cursor
    /// WITHOUT advancing the save-buffer pointer.
    pub fn save_game_save(&self, buf: &mut SaveBuffer) -> bool {
        let mut bytes = [0u8; 8];
        bytes[0..4].copy_from_slice(&self.state.to_le_bytes());
        bytes[4..8].copy_from_slice(&self.timer.to_le_bytes());
        buf.write_bytes_in_place(&bytes);
        true
    }

    /// `C_bridge::Collision` (`Game.exe` `0x0056a7e0`, RVA `0x16a7e0`, `C_bridge.cpp:849`).
    pub fn collision(&self, params: &CollisionParams, host: &mut dyn BridgeHost) -> bool {
        if let Some(player_id) = params.actor_id.filter(|_| params.actor_type == ACTOR_PLAYER) {
            host.player_set_energy_zero(player_id);
            host.actor_hit(
                player_id,
                HitParams {
                    hit_type: HIT_LANDING,
                    v1: params.v2,
                    v2: params.v1,
                    v3: -params.v2,
                    force: 1.0,
                    attacker: None,
                    part: HIT_PART_BODY,
                    frame: None,
                },
            );
        }
        false
    }
}

/// Evaluates the cubic Hermite spline used by `C_bridge::Update` for steamship movement.
#[inline]
fn eval_hermite(p0: Vec3, p1: Vec3, d0: Vec3, d1: Vec3, len: f32, t: f32) -> Vec3 {
    let t2 = t * t;
    let t3 = t2 * t;
    let h1 = 2.0 * t3 - 3.0 * t2 + 1.0;
    let h2 = -2.0 * t3 + 3.0 * t2;
    let h3 = t3 - 2.0 * t2 + t;
    let h4 = t3 - t2;
    p0 * h1 + p1 * h2 + d0 * (len * h3) + d1 * (len * h4)
}

/// Parses `tables\parnik.def` (2 unused u32 counts + 4x7 `G_ParnikUzel` nodes),
/// or fills all nodes with `(pos = (0,0,0), dir = (1,0,0))` if absent or truncated.
fn parse_parnik_def_into(
    raw: Option<&[u8]>,
    uzly: &mut [[ParnikNode; PARNIK_NODES]; PARNIK_ROUTES],
) {
    let expected = 8 + PARNIK_ROUTES * PARNIK_NODES * 24;
    if let Some(data) = raw.filter(|d| d.len() >= expected) {
        let mut off = 8; // skip unused routes & nodes counts
        for route in uzly.iter_mut() {
            for node in route.iter_mut() {
                let px = read_le_f32(data, off);
                let py = read_le_f32(data, off + 4);
                let pz = read_le_f32(data, off + 8);
                let dx = read_le_f32(data, off + 12);
                let dy = read_le_f32(data, off + 16);
                let dz = read_le_f32(data, off + 20);
                node.pos = Vec3::new(px, py, pz);
                node.dir = Vec3::new(dx, dy, dz);
                off += 24;
            }
        }
        return;
    }
    for route in uzly.iter_mut() {
        for node in route.iter_mut() {
            node.pos = Vec3::ZERO;
            node.dir = Vec3::UNIT_X;
        }
    }
}

#[inline]
fn read_le_f32(data: &[u8], off: usize) -> f32 {
    let mut arr = [0u8; 4];
    arr.copy_from_slice(&data[off..off + 4]);
    f32::from_le_bytes(arr)
}

// ============================================================================
// Section 4: C_detector (game/actors/C_detector.cpp & C_detector.h — 8 functions)
// ============================================================================

/// Decoded script parameters for `C_program::S_instruction`.
#[derive(Debug, Clone, PartialEq, Default)]
pub enum ScriptParams {
    #[default]
    None,
    Int(i32),
    TwoInts(i32, i32),
    IntFloat(i32, f32),
    Label(String),
    Raw(String),
}

/// Compiled script instruction matching `C_program::S_instruction`.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ScriptInstruction {
    pub command: i32,
    pub params: ScriptParams,
}

/// Script patch override entry matching `C_program::S_prog_change`.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ProgramPatchEntry {
    pub mission: String,
    pub program: Option<String>,
    pub frame: Option<String>,
    pub source: Option<String>,
}

/// Host interface for `C_detector` base-class hooks (`C_actor` + `C_program`).
pub trait DetectorHost {
    fn actor_duplicate_from(&mut self, src_actor: ActorId);
    fn mission_name(&self) -> &str;
    fn frame_name(&self, frm: FrameId) -> Option<&str>;
    fn patch_entries(&self) -> &[ProgramPatchEntry];
    fn call_process(&mut self, time: u32);
    fn clear_after_end(&mut self);
}

/// Pure-std behavioral model of `C_detector` (`game/actors/C_detector.h`, `C_detector.cpp`).
#[derive(Debug, Clone, PartialEq)]
pub struct DetectorActor {
    pub actor_id: ActorId,
    pub actor_type: i32,
    pub frame: Option<FrameId>,
    pub not_saved: bool,

    // C_program base fields (`C_program.h`)
    pub name: Option<String>,
    pub source: Option<String>,
    pub instructions: Vec<ScriptInstruction>,
    pub cur_command: i32,
    pub prev_command: i32,
    pub command_time: u32,
    pub ai_priority: f32,

    // C_detector-specific fields (`C_detector.h`)
    pub human_types: i32,
    pub signal: bool,
    pub wait_for_use: bool,
    pub wait_for_hit: bool,
    pub dyn_colls: bool,
}

impl Default for DetectorActor {
    fn default() -> Self {
        Self::new(0)
    }
}

impl DetectorActor {
    /// Matches `C_detector::C_detector()` (`0x432880`).
    pub fn new(actor_id: ActorId) -> Self {
        Self {
            actor_id,
            actor_type: ACTOR_DETECTOR,
            frame: None,
            not_saved: false,
            name: None,
            source: None,
            instructions: Vec::new(),
            cur_command: 0,
            prev_command: -1,
            command_time: 0,
            ai_priority: 0.5,
            human_types: 0,
            signal: false,
            wait_for_use: false,
            wait_for_hit: false,
            dyn_colls: false,
        }
    }

    /// `C_detector::DuplicateFrom` (`Game.exe` `0x004329c0`, RVA `0x329c0`, `C_detector.cpp:47`).
    ///
    /// Copies base actor metadata, duplicates `C_program` source (`DuplicateProgramFrom`),
    /// and copies `human_types`.
    pub fn duplicate_from(&mut self, src: &Self, host: &mut dyn DetectorHost) {
        host.actor_duplicate_from(src.actor_id);
        self.source = src.source.clone();
        self.human_types = src.human_types;
    }

    /// `C_detector::SaveData` (`Game.exe` `0x00432ac0`, RVA `0x32ac0`, `C_detector.cpp:85`).
    ///
    /// Writes version byte `1`, `human_types` (i32 LE), then `C_program::SaveSourceCode`
    /// (version byte `1`, `name` length + bytes, `source` length + bytes).
    pub fn save_data(&self, chunk: &mut ChunkBuffer) -> bool {
        chunk.write_u8(1);
        chunk.write_i32(self.human_types);
        self.save_source_code(chunk)
    }

    /// `C_detector::LoadData` (`Game.exe` `0x00432b20`, RVA `0x32b20`, `C_detector.cpp:95`).
    ///
    /// Reads unchecked version byte, `human_types` (i32 LE), then `C_program::LoadSourceCode`
    /// (including `TryChangeProgramData` patch resolution).
    pub fn load_data(&mut self, chunk: &mut ChunkBuffer, host: &dyn DetectorHost) -> bool {
        let Some(_version) = chunk.read_u8() else {
            return false;
        };
        let Some(human_types) = chunk.read_i32() else {
            return false;
        };
        self.human_types = human_types;
        self.load_source_code(chunk, host)
    }

    /// `C_detector::AI` (`Game.exe` `0x00432d70`, RVA `0x32d70`, `C_detector.cpp:162`).
    pub fn ai(&mut self, time: u32, host: &mut dyn DetectorHost) {
        if (self.cur_command as u32 as usize) < self.instructions.len() {
            host.call_process(time);
        } else {
            host.clear_after_end();
        }
    }

    /// `C_detector::DecodeParams` (`Game.exe` `0x00433ce0`, RVA `0x33ce0`, `C_detector.cpp:391`).
    ///
    /// Delegates to `C_program::DecodeParams`, parsing command arguments into `ins.params`.
    pub fn decode_params(&self, params: &str, ins: &mut ScriptInstruction) -> bool {
        program_decode_params(params, ins)
    }

    /// `C_detector::DecodeInstruction` (`Game.exe` `0x00433cf0`, RVA `0x33cf0`, `C_detector.cpp:397`).
    ///
    /// Delegates to `C_program::DecodeInstruction`, matching the leading command keyword
    /// case-insensitively and returning `(CMD_*, matched_len)` (or `(-1, 0)` on no match).
    pub fn decode_instruction(&self, line: &str, len: &mut usize) -> i32 {
        program_decode_instruction(line, len)
    }

    /// `C_detector::DecompileCommand` (`Game.exe` `0x00433d00`, RVA `0x33d00`, `C_detector.cpp:403`).
    ///
    /// Delegates to `C_program::DecompileCommand`, which is an intentional no-op in VC6 `Game.exe`.
    pub fn decompile_command(&self, _index: i32, _out: &mut String) {
        program_decompile_command(_index, _out);
    }

    /// `C_detector::GetProgram` (`Game.exe` `0x00434020`, RVA `0x34020`, `C_detector.h:59`).
    pub fn get_program(&self) -> &[ScriptInstruction] {
        &self.instructions
    }

    /// Mutable accessor companion to `C_detector::GetProgram` (`&instructions`).
    pub fn get_program_mut(&mut self) -> &mut Vec<ScriptInstruction> {
        &mut self.instructions
    }

    /// Exact `C_program::SaveSourceCode` (`0x460ba0`).
    fn save_source_code(&self, chunk: &mut ChunkBuffer) -> bool {
        chunk.write_u8(1);
        match &self.name {
            Some(n) if !n.is_empty() => {
                chunk.write_i32(n.len() as i32);
                chunk.write_bytes(n.as_bytes());
            }
            _ => chunk.write_i32(0),
        }
        match &self.source {
            Some(s) if !s.is_empty() => {
                chunk.write_i32(s.len() as i32);
                chunk.write_bytes(s.as_bytes());
            }
            _ => chunk.write_i32(0),
        }
        true
    }

    /// Exact `C_program::LoadSourceCode` (`0x460c90`) + `TryChangeProgramData` (`0x461420`).
    fn load_source_code(&mut self, chunk: &mut ChunkBuffer, host: &dyn DetectorHost) -> bool {
        self.load_source_code_inner(chunk, host).is_some()
    }

    fn load_source_code_inner(
        &mut self,
        chunk: &mut ChunkBuffer,
        host: &dyn DetectorHost,
    ) -> Option<()> {
        self.name = None;
        self.source = None;
        let _version = chunk.read_u8()?;
        let name_len = usize::try_from(chunk.read_i32()?).ok()?;
        if name_len > 0 {
            let bytes = chunk.read_vec(name_len)?;
            self.name = Some(String::from_utf8_lossy(&bytes).into_owned());
        }
        let src_len = usize::try_from(chunk.read_i32()?).ok()?;
        if src_len > 0 {
            let bytes = chunk.read_vec(src_len)?;
            self.source = Some(String::from_utf8_lossy(&bytes).into_owned());
        }
        self.try_change_program_data(host);
        Some(())
    }

    /// Exact `C_program::TryChangeProgramData` (`0x461420`): scans patch table from back to front.
    fn try_change_program_data(&mut self, host: &dyn DetectorHost) {
        let mission = host.mission_name();
        let frm_name = self.frame.and_then(|f| host.frame_name(f));
        for entry in host.patch_entries().iter().rev() {
            if !equal_final_path(&entry.mission, mission) {
                continue;
            }
            let program_fits = match (&self.name, &entry.program) {
                (Some(a), Some(b)) => a.eq_ignore_ascii_case(b),
                (None, None) => true,
                _ => false,
            };
            let frame_fits = match (frm_name, &entry.frame) {
                (Some(a), Some(b)) => a.eq_ignore_ascii_case(b),
                (None, None) => true,
                _ => false,
            };
            if program_fits && frame_fits {
                self.source = entry.source.clone();
                break;
            }
        }
    }
}

/// Exact `EqualFinalPath` (`C_program.cpp:250`).
fn equal_final_path(path1: &str, path2: &str) -> bool {
    let n1 = path1.rsplit('\\').next().unwrap_or(path1);
    let n2 = path2.rsplit('\\').next().unwrap_or(path2);
    n1.eq_ignore_ascii_case(n2)
}

/// Command name table for `C_program::DecodeInstruction` (detector & core script commands).
const PROGRAM_COMMANDS: &[(&str, i32)] = &[
    ("detector_createdyncoll", CMD_DETECTOR_CREATEDYNCOLL),
    ("detector_erasedyncoll", CMD_DETECTOR_ERASEDYNCOLL),
    ("detector_waitforuse", CMD_DETECTOR_WAITFORUSE),
    ("detector_waitforhit", CMD_DETECTOR_WAITFORHIT),
    ("detector_setsignal", CMD_DETECTOR_SETSIGNAL),
    ("detector_issignal", CMD_DETECTOR_ISSIGNAL),
    ("detector_inrange", CMD_DETECTOR_INRANGE),
    ("program_storage", CMD_PROGRAM_STORAGE),
    ("dim_flt", CMD_DIM_FLT),
    ("return", CMD_RETURN),
    ("label", CMD_LABEL),
    ("gosub", CMD_GOSUB),
    ("goto", CMD_GOTO),
    ("wait", CMD_WAIT),
    ("end", CMD_END),
];

fn program_decode_instruction(line: &str, len: &mut usize) -> i32 {
    let trimmed = line.trim_start();
    let lower = trimmed.to_ascii_lowercase();
    for &(keyword, cmd_id) in PROGRAM_COMMANDS {
        if lower.starts_with(keyword) {
            let after = &trimmed[keyword.len()..];
            let boundary_ok = after.is_empty()
                || after.starts_with(|c: char| c.is_ascii_whitespace() || c == ',' || c == '(');
            if boundary_ok {
                *len = keyword.len();
                return cmd_id;
            }
        }
    }
    *len = 0;
    -1
}

fn program_decode_params(params: &str, ins: &mut ScriptInstruction) -> bool {
    let trimmed = params.trim();
    match ins.command {
        CMD_END
        | CMD_RETURN
        | CMD_PROGRAM_STORAGE
        | CMD_DETECTOR_WAITFORHIT
        | CMD_DETECTOR_CREATEDYNCOLL
        | CMD_DETECTOR_ERASEDYNCOLL => {
            ins.params = ScriptParams::None;
            true
        }
        CMD_WAIT | CMD_DIM_FLT => match trimmed.parse::<i32>() {
            Ok(v) => {
                ins.params = ScriptParams::Int(v);
                true
            }
            Err(_) => false,
        },
        CMD_LABEL | CMD_GOTO | CMD_GOSUB => {
            if trimmed.is_empty() {
                return false;
            }
            ins.params = ScriptParams::Label(trimmed.to_string());
            true
        }
        CMD_DETECTOR_INRANGE => {
            let mut parts = trimmed.split(',');
            let Some(reg_str) = parts.next().map(str::trim) else {
                return false;
            };
            let Some(range_str) = parts.next().map(str::trim) else {
                return false;
            };
            if parts.next().is_some() {
                return false;
            }
            let (Ok(reg), Ok(range)) = (reg_str.parse::<i32>(), range_str.parse::<f32>()) else {
                return false;
            };
            ins.params = ScriptParams::IntFloat(reg, range);
            true
        }
        CMD_DETECTOR_WAITFORUSE | CMD_DETECTOR_ISSIGNAL | CMD_DETECTOR_SETSIGNAL => {
            let mut parts = trimmed.split(',');
            let Some(a_str) = parts.next().map(str::trim) else {
                return false;
            };
            let Ok(a) = a_str.parse::<i32>() else {
                return false;
            };
            match parts.next() {
                Some(b_str) => match b_str.trim().parse::<i32>() {
                    Ok(b) => {
                        ins.params = ScriptParams::TwoInts(a, b);
                        true
                    }
                    Err(_) => false,
                },
                None => {
                    ins.params = ScriptParams::TwoInts(a, 0);
                    true
                }
            }
        }
        _ => {
            ins.params = ScriptParams::Raw(trimmed.to_string());
            true
        }
    }
}

fn program_decompile_command(_index: i32, _out: &mut String) {}

// ============================================================================
// Unit Tests (covering all 32 VC6-matched functions)
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    // ------------------------------------------------------------------------
    // Player Test Harness & Tests (9 functions)
    // ------------------------------------------------------------------------

    struct MockPlayerHost {
        human_init_ok: bool,
        human_save_ok: bool,
        human_load_ok: bool,
        is_active_player: bool,
        camera_mode: u32,
        look_from_eyes: bool,
        inside_view: bool,
        cam_pos: Vec3,
        cam_dir: Vec3,
        values: [f32; NUM_CONTROLS],
        pressed: [f32; NUM_CONTROLS],
        mouse_buttons: u32,
        racing: bool,
        can_aimed: bool,
        car_energies: BTreeMap<ActorId, f32>,
        events: Vec<String>,
    }

    impl Default for MockPlayerHost {
        fn default() -> Self {
            Self {
                human_init_ok: true,
                human_save_ok: true,
                human_load_ok: true,
                is_active_player: true,
                camera_mode: 1,
                look_from_eyes: false,
                inside_view: false,
                cam_pos: Vec3::ZERO,
                cam_dir: Vec3::UNIT_Z,
                values: [0.0; NUM_CONTROLS],
                pressed: [0.0; NUM_CONTROLS],
                mouse_buttons: 0,
                racing: false,
                can_aimed: true,
                car_energies: BTreeMap::new(),
                events: Vec::new(),
            }
        }
    }

    impl PlayerHost for MockPlayerHost {
        fn human_init(&mut self, frm: Option<FrameId>) -> bool {
            self.events.push(format!("human_init:{frm:?}"));
            self.human_init_ok
        }
        fn human_duplicate_from(&mut self, src_actor: ActorId) {
            self.events.push(format!("human_duplicate:{src_actor}"));
        }
        fn human_save_data(&mut self, chunk: &mut ChunkBuffer) -> bool {
            if self.human_save_ok {
                chunk.write_u8(0xAA);
            }
            self.human_save_ok
        }
        fn human_load_data(&mut self, chunk: &mut ChunkBuffer) -> bool {
            if !self.human_load_ok {
                return false;
            }
            chunk.read_u8() == Some(0xAA)
        }
        fn human_save_game_save(&mut self, buf: &mut SaveBuffer) -> bool {
            if self.human_save_ok {
                buf.write_u8(0x55);
            }
            self.human_save_ok
        }
        fn human_save_game_load(&mut self, buf: &mut SaveBuffer) -> bool {
            if !self.human_load_ok {
                return false;
            }
            buf.read_u8() == Some(0x55)
        }
        fn human_death(&mut self) {
            self.events.push("human_death".to_string());
        }
        fn human_ai(&mut self, time: u32) {
            self.events.push(format!("human_ai:{time}"));
        }
        fn human_update(&mut self, time: u32) {
            self.events.push(format!("human_update:{time}"));
        }
        fn is_active_player(&self) -> bool {
            self.is_active_player
        }
        fn camera_mode(&self) -> u32 {
            self.camera_mode
        }
        fn camera_look_from_eyes(&self) -> bool {
            self.look_from_eyes
        }
        fn camera_is_inside_view(&self) -> bool {
            self.inside_view
        }
        fn camera_world_pos_dir(&self) -> (Vec3, Vec3) {
            (self.cam_pos, self.cam_dir)
        }
        fn camera_set_mode(&mut self, mode: u32, flag: bool) {
            self.events.push(format!("cam_mode:{mode}:{flag}"));
        }
        fn camera_set_recoil(&mut self, recoil: f32) {
            self.events.push(format!("cam_recoil:{recoil:.3}"));
        }
        fn camera_enable_free_look(&mut self, on: bool, reset: bool) {
            self.events.push(format!("free_look:{on}:{reset}"));
        }
        fn set_sniper_mode(&mut self, on: bool) {
            self.events.push(format!("sniper:{on}"));
            if !on && self.camera_mode == CAMERA_CP_SNIPER {
                self.camera_mode = 1;
            }
        }
        fn indicator_player_set_lives(&mut self, lives: u32) {
            self.events.push(format!("lives:{lives}"));
        }
        fn indicator_set_aimed(&mut self) {
            self.events.push("ind_aimed".to_string());
        }
        fn indicator_set_car_damage(&mut self, damage: f32) {
            self.events.push(format!("car_dmg:{damage:.2}"));
        }
        fn indicator_add_flags(&mut self, flags: u32) {
            self.events.push(format!("ind_add:{flags:#x}"));
        }
        fn indicator_remove_flags(&mut self, flags: u32) {
            self.events.push(format!("ind_rem:{flags:#x}"));
        }
        fn indicator_tachometr_set_gear(&mut self, gear: i32, auto_gearing: bool) {
            self.events.push(format!("tacho_gear:{gear}:{auto_gearing}"));
        }
        fn indicator_tachometr_set_values(
            &mut self,
            speed: f32,
            rpm_ratio: f32,
            fuel_ratio: f32,
            odometer: f32,
        ) {
            self.events.push(format!(
                "tacho_vals:{speed:.1}:{rpm_ratio:.2}:{fuel_ratio:.2}:{odometer:.1}"
            ));
        }
        fn indicator_player_set_accuracy(&mut self, accuracy: f32) {
            self.events.push(format!("acc:{accuracy:.3}"));
        }
        fn control_values(&self) -> [f32; NUM_CONTROLS] {
            self.values
        }
        fn control_pressed(&self) -> [f32; NUM_CONTROLS] {
            self.pressed
        }
        fn mouse_buttons(&self) -> u32 {
            self.mouse_buttons
        }
        fn is_racing(&self) -> bool {
            self.racing
        }
        fn frame_set_on(&mut self, frm: FrameId, on: bool) {
            self.events.push(format!("frm_on:{frm}:{on}"));
        }
        fn car_set_inside_view(&mut self, car_id: ActorId, hide: bool) {
            self.events.push(format!("car_inside:{car_id}:{hide}"));
        }
        fn car_show_energy(&self, car_id: ActorId) -> f32 {
            self.car_energies.get(&car_id).copied().unwrap_or(1.0)
        }
        fn objectives_display(&mut self) {
            self.events.push("objectives".to_string());
        }
        fn set_alpha(&mut self, alpha: f32) {
            self.events.push(format!("alpha:{alpha:.3}"));
        }
        fn ai_walk(&mut self, time: u32, _v: &[f32; NUM_CONTROLS], _p: &[f32; NUM_CONTROLS]) {
            self.events.push(format!("ai_walk:{time}"));
        }
        fn ai_drive(&mut self, time: u32, _v: &[f32; NUM_CONTROLS], _p: &[f32; NUM_CONTROLS]) {
            self.events.push(format!("ai_drive:{time}"));
        }
        fn ai_car_fire(&mut self, time: u32, _v: &[f32; NUM_CONTROLS], _p: &[f32; NUM_CONTROLS]) {
            self.events.push(format!("ai_car_fire:{time}"));
        }
        fn pose_null_rotate(&mut self) {
            self.events.push("pose_null".to_string());
        }
        fn pose_set_aimed(&mut self, pos: Vec3) {
            self.events.push(format!("pose_aimed:{:.1}", pos.z));
        }
        fn pose_set_normal(&mut self, pos: Vec3) {
            self.events.push(format!("pose_normal:{:.1}", pos.z));
        }
        fn can_aimed(&self) -> bool {
            self.can_aimed
        }
        fn do_aimed(&mut self, on: bool) {
            self.events.push(format!("do_aimed:{on}"));
        }
        fn do_ab_owner_car(&mut self) {
            self.events.push("ab_car".to_string());
        }
        fn do_ab_owner_null(&mut self) {
            self.events.push("ab_null".to_string());
        }
        fn stop_3d_sound(&mut self, sound_id: i32, immediate: bool, fade: f32) {
            self.events
                .push(format!("stop_snd:{sound_id}:{immediate}:{fade:.3}"));
        }
        fn police_car_steal(&mut self, stealing: bool, flag: bool) {
            self.events.push(format!("police_steal:{stealing}:{flag}"));
        }
    }

    #[test]
    fn player_init_duplicate_savedata_death_update() {
        let mut p = PlayerActor::new();
        let mut host = MockPlayerHost {
            human_init_ok: false,
            ..Default::default()
        };
        assert!(!p.init(Some(10), &mut host));
        assert_eq!(p.human_type, 0);

        host.human_init_ok = true;
        assert!(p.init(Some(10), &mut host));
        assert_eq!(p.human_type, HUMAN_TYPE_PLAYER);
        assert_eq!(p.frame, Some(10));

        p.duplicate_from(42, &mut host);
        assert!(host.events.iter().any(|e| e == "human_duplicate:42"));

        let mut chunk = ChunkBuffer::new();
        assert!(p.save_data(&mut chunk, &mut host));
        chunk.pos = 0;
        assert!(p.load_data(&mut chunk, &mut host));

        p.death(&mut host);
        p.update(33, &mut host);
        assert!(host.events.iter().any(|e| e == "human_death"));
        assert!(host.events.iter().any(|e| e == "human_update:33"));
    }

    #[test]
    fn player_savegame_roundtrip_resets_fade_and_clamps_health() {
        let mut p = PlayerActor::new();
        p.primary_controls = 0x000a;
        p.turn_last = 0.25;
        p.turn_idle = 0.05;
        p.turn_pending = -0.1;
        p.fade_alpha = 0.75;
        p.fade_target = 0.25;
        p.recoil = 0.6;
        p.aim_time = 2500;
        p.horn = true;
        p.always_run = false;
        p.controls_locked = true;

        let mut host = MockPlayerHost::default();
        let mut buf = SaveBuffer::new();
        assert!(p.save_game_save(&mut buf, &mut host));
        // 1 byte human prefix + 0x22 bytes S_player_savegame
        assert_eq!(buf.data.len(), 1 + PLAYER_SAVEGAME_SIZE);

        let mut loaded = PlayerActor::new();
        loaded.properties[HUMAN_PROPERTY_ENERGY] = 250.0; // exceeds max 200 -> clamped
        host.camera_mode = CAMERA_CP_SNIPER;
        buf.pos = 0;
        assert!(loaded.save_game_load(&mut buf, &mut host));
        assert_eq!(loaded.primary_controls, 0x000a);
        assert!((loaded.turn_last - 0.25).abs() < 1e-6);
        assert!((loaded.recoil - 0.6).abs() < 1e-6);
        assert_eq!(loaded.aim_time, 2500);
        assert!(loaded.horn);
        assert!(!loaded.always_run);
        assert!(loaded.controls_locked);
        // SaveGameLoad resets fade_alpha to 0 and fade_target to 1
        assert!((loaded.fade_alpha - 0.0).abs() < 1e-6);
        assert!((loaded.fade_target - 1.0).abs() < 1e-6);
        assert!((loaded.properties[HUMAN_PROPERTY_ENERGY] - 200.0).abs() < 1e-6);
        assert!(host.events.iter().any(|e| e == "sniper:false"));
        assert!(host.events.iter().any(|e| e == "lives:100"));
        assert!(host.events.iter().any(|e| e == "ind_aimed"));

        // Bad version rejected
        buf.data[1] = 99;
        buf.pos = 0;
        assert!(!loaded.save_game_load(&mut buf, &mut host));

        // Alive with tiny energy clamps lives to minimum 1
        buf.data[1] = PLAYER_SAVEGAME_VERSION;
        buf.pos = 0;
        loaded.properties[HUMAN_PROPERTY_ENERGY] = 0.5;
        loaded.alive = true;
        host.events.clear();
        assert!(loaded.save_game_load(&mut buf, &mut host));
        assert!(host.events.iter().any(|e| e == "lives:1"));
    }

    #[test]
    fn player_ai_on_foot_fade_recoil_aim_and_steal_cancel() {
        let mut p = PlayerActor::new();
        p.frame = Some(7);
        p.damage_car = Some(99);
        p.car_damage_time = 100;
        p.fade_alpha = 1.0;
        p.weapon_kind = 1; // pistol
        p.aimed = true;
        p.aim_time = 50;
        p.recoil = 0.5;
        p.action_state = HUMAN_ACTION_STEAL;
        p.steal_time = 3000;
        p.action_time = 2000; // elapsed 1000 > 750
        p.steal_sound = 12;
        p.stealing_car = Some(88);
        p.weapon_model = Some(21);
        p.weapon_model2 = Some(22);

        let mut host = MockPlayerHost {
            look_from_eyes: true,
            inside_view: true,
            ..Default::default()
        };
        host.car_energies.insert(99, 0.4);
        host.pressed[CTRL_CAMERA] = 1.0;
        host.values[CTRL_OBJECTIVES] = 1.0;

        p.ai(100, &mut host);

        // Car damage bar expired
        assert_eq!(p.car_damage_time, -1);
        assert!(p.damage_car.is_none());
        assert!(host.events.iter().any(|e| e == "car_dmg:0.60"));
        assert!(host
            .events
            .iter()
            .any(|e| e == &format!("ind_rem:{INDF_CAR_DAMAGE:#x}")));

        // Fade stepped down by 100 * 0.003 = 0.3 -> 0.7
        assert!((p.fade_alpha - 0.7).abs() < 1e-5);
        assert!(host.events.iter().any(|e| e == "frm_on:7:false"));
        assert!(host.events.iter().any(|e| e == "objectives"));
        assert!(host.events.iter().any(|e| e == "ai_walk:100"));
        assert!(host.events.iter().any(|e| e == "pose_aimed:10.0"));

        // Aim timed out and recoil decayed by 0.1
        assert_eq!(p.aim_time, 0);
        assert!(host.events.iter().any(|e| e == "do_aimed:false"));
        assert!((p.recoil - 0.4).abs() < 1e-5);
        assert!(host.events.iter().any(|e| e == "acc:2.200"));

        // Theft cancelled
        assert_eq!(p.action_state, HUMAN_ACTION_STAND);
        assert!(p.stealing_car.is_none());
        assert_eq!(p.action_time, -1);
        assert!(host.events.iter().any(|e| e == "frm_on:21:true"));
        assert!(host.events.iter().any(|e| e == "frm_on:22:true"));
        assert!(host.events.iter().any(|e| e == "stop_snd:12:false:0.001"));
        assert!(host.events.iter().any(|e| e == "police_steal:false:false"));
        assert!(host.events.iter().any(|e| e == "free_look:false:false"));
    }

    #[test]
    fn player_ai_driving_passenger_and_locked_controls() {
        let mut p = PlayerActor::new();
        p.car = Some(PlayerVehicleInfo {
            actor_id: 50,
            actor_type: ACTOR_CAR,
            subtype: 1,
            speed: 0.2,
            gear: 2,
            auto_gearing: true,
            rotations: 1500.0,
            max_rotations: 3000.0,
            tank_fuel: 25.0,
            tank_size: 50.0,
            odometer: 12.5,
            car_energy: 0.8,
        });
        p.seat = 0;
        p.action_state = HUMAN_ACTION_CAR;

        let mut host = MockPlayerHost::default();
        host.pressed[CTRL_ACTION] = 1.0;
        p.ai(16, &mut host);
        assert!(host
            .events
            .iter()
            .any(|e| e == &format!("ind_add:{INDF_ACTION:#x}")));
        assert!(host.events.iter().any(|e| e == "ai_drive:16"));
        assert!(host.events.iter().any(|e| e == "ab_car"));

        // Passenger seat calls AI_car_fire
        host.events.clear();
        p.seat = 1;
        p.ai(16, &mut host);
        assert!(host.events.iter().any(|e| e == "ai_car_fire:16"));

        // Controls locked in driver seat updates tachometer + car damage only
        host.events.clear();
        p.seat = 0;
        p.controls_locked = true;
        p.can_car_damage = true;
        p.ai(16, &mut host);
        assert!(host.events.iter().any(|e| e == "tacho_gear:2:true"));
        assert!(host
            .events
            .iter()
            .any(|e| e == "tacho_vals:0.2:0.50:0.50:12.5"));
        assert!(host.events.iter().any(|e| e == "car_dmg:0.20"));
        assert!(!host.events.iter().any(|e| e.starts_with("ai_drive")));
    }

    // ------------------------------------------------------------------------
    // Grenade Test Harness & Tests (8 functions)
    // ------------------------------------------------------------------------

    struct MockGrenadeHost {
        materials: Vec<i32>,
        cam_pos: Vec3,
        game_sounds: i32,
        particles: i32,
        frame_pos: BTreeMap<FrameId, Vec3>,
        frame_mat: BTreeMap<FrameId, Mat4>,
        actor_frames: BTreeMap<ActorId, FrameId>,
        explosions: Vec<ExplosionRequest>,
        fires: Vec<FireRequest>,
        events: Vec<String>,
    }

    impl Default for MockGrenadeHost {
        fn default() -> Self {
            Self {
                materials: vec![101, 102],
                cam_pos: Vec3::ZERO,
                game_sounds: OPTION_HIGH,
                particles: OPTION_HIGH,
                frame_pos: BTreeMap::new(),
                frame_mat: BTreeMap::new(),
                actor_frames: BTreeMap::new(),
                explosions: Vec::new(),
                fires: Vec::new(),
                events: Vec::new(),
            }
        }
    }

    impl GrenadeHost for MockGrenadeHost {
        fn bottle_ai(&mut self, time: u32) {
            self.events.push(format!("bottle_ai:{time}"));
        }
        fn bottle_update(&mut self, time: u32) {
            self.events.push(format!("bottle_update:{time}"));
        }
        fn bottle_game_done(&mut self) {
            self.events.push("bottle_game_done".to_string());
        }
        fn bottle_save_game_get_size(&self) -> i32 {
            (ACTOR_SAVEGAME_SIZE + BOTTLE_SAVEGAME_SIZE) as i32
        }
        fn actor_save_game_save(&mut self, buf: &mut SaveBuffer) -> bool {
            buf.write_bytes(&[0x03; ACTOR_SAVEGAME_SIZE]);
            true
        }
        fn actor_save_game_load(&mut self, buf: &mut SaveBuffer) -> bool {
            buf.read_vec(ACTOR_SAVEGAME_SIZE).is_some()
        }
        fn bottle_collision(&mut self, params: &mut CollisionParams) -> bool {
            self.events.push(format!("bottle_coll:{}", params.actor_type));
            true
        }
        fn bottle_hit(&mut self, params: &mut HitParams) -> bool {
            self.events.push(format!("bottle_hit:{}", params.hit_type));
            true
        }
        fn material_grenade_sound(&self, material_id: usize) -> Option<i32> {
            self.materials.get(material_id).copied()
        }
        fn active_camera_world_pos(&self) -> Vec3 {
            self.cam_pos
        }
        fn options_game_sounds(&self) -> i32 {
            self.game_sounds
        }
        fn options_particles(&self) -> i32 {
            self.particles
        }
        fn play_material_sound_at(&mut self, _pos: Vec3, sound_id: i32) {
            self.events.push(format!("mat_snd:{sound_id}"));
        }
        fn frame_world_pos(&self, frm: FrameId) -> Vec3 {
            self.frame_pos.get(&frm).copied().unwrap_or(Vec3::ZERO)
        }
        fn frame_world_matrix(&self, frm: FrameId) -> Mat4 {
            self.frame_mat.get(&frm).copied().unwrap_or(Mat4::IDENTITY)
        }
        fn frame_unlink_and_release(&mut self, frm: FrameId) {
            self.events.push(format!("unlink_release:{frm}"));
        }
        fn actor_frame(&self, actor_id: ActorId) -> Option<FrameId> {
            self.actor_frames.get(&actor_id).copied()
        }
        fn new_explosion(&mut self, req: ExplosionRequest) {
            self.explosions.push(req);
        }
        fn new_small_fires(&mut self, _pos: Vec3, count: i32) {
            self.events.push(format!("small_fires:{count}"));
        }
        fn create_particle(&mut self, particle_id: i32, _pos: Vec3, _dir: Vec3, _variant: i32) {
            self.events.push(format!("particle:{particle_id}"));
        }
        fn new_fire(&mut self, req: FireRequest) {
            self.fires.push(req);
        }
        fn invalidate_actor(&mut self, actor_id: ActorId, flag: bool) {
            self.events.push(format!("invalidate:{actor_id}:{flag}"));
        }
        fn remove_temporary_actor(&mut self, actor_id: ActorId) {
            self.events.push(format!("remove_temp:{actor_id}"));
        }
    }

    #[test]
    fn grenade_ai_explode_fire_attach_and_fast_fall() {
        let mut g = GrenadeActor::new(77);
        g.frame = Some(5);
        g.pos = Vec3::new(10.0, 2.0, 0.0);
        g.hit = true;
        g.hit_material = 1;
        g.hit_actor = Some(300);
        g.timer = true;
        g.fuse_time = 100;
        g.explode = true;
        g.fire = true;

        let mut host = MockGrenadeHost::default();
        host.frame_pos.insert(5, Vec3::new(10.0, 2.0, 0.0));
        host.actor_frames.insert(300, 301);
        host.frame_mat
            .insert(301, Mat4::translation(Vec3::new(4.0, 1.0, -2.0)));

        // First tick: fuse_time becomes 0 (not < 0), plays material sound only
        g.ai(100, &mut host);
        assert_eq!(g.fuse_time, 0);
        assert!(host.events.iter().any(|e| e == "mat_snd:102"));
        assert!(host.explosions.is_empty());

        // Second tick: fuse_time becomes -10 -> explodes + sets fire in hit_actor's local frame
        g.ai(10, &mut host);
        assert_eq!(host.explosions.len(), 1);
        assert_eq!(host.explosions[0].sound_id, SOUND_EXPLOSION);
        assert_eq!(host.fires.len(), 1);
        assert_eq!(host.fires[0].parent_frame, Some(301));
        assert!((host.fires[0].pos.x - 6.0).abs() < 1e-5);
        assert!((host.fires[0].pos.y - 1.0).abs() < 1e-5);
        assert!((host.fires[0].pos.z - 2.0).abs() < 1e-5);
        assert!(host.events.iter().any(|e| e == "small_fires:4"));
        assert!(host
            .events
            .iter()
            .any(|e| e == &format!("particle:{PARTICLE_GRENADE_FIRE}")));
        assert!(host.events.iter().any(|e| e == "invalidate:77:false"));
        assert!(host.events.iter().any(|e| e == "remove_temp:77"));

        // Fast fall removes temporary actor without exploding
        let mut falling = GrenadeActor::new(78);
        falling.timer = true;
        falling.fuse_time = -1;
        falling.explode = true;
        falling.fall_speed = 55.0;
        host.explosions.clear();
        host.events.clear();
        falling.ai(16, &mut host);
        assert!(host.explosions.is_empty());
        assert!(host.events.iter().any(|e| e == "remove_temp:78"));
    }

    #[test]
    fn grenade_update_gamedone_savegame_collision_and_hit() {
        let mut g = GrenadeActor::new(80);
        g.frame = Some(9);
        g.timer = true;
        g.fuse_time = 1234;
        g.impact = true;
        g.explode = true;
        g.explosion_radius = 12.5;
        g.explosion_power = 350.0;
        g.fire = true;
        g.fire_time = 4500;
        g.fire_range = 3.0;
        g.fire_damage = 45.0;

        let mut host = MockGrenadeHost::default();
        g.update(16, &mut host);
        assert!(host.events.iter().any(|e| e == "bottle_update:16"));

        assert_eq!(
            g.save_game_get_size(&host),
            (ACTOR_SAVEGAME_SIZE + BOTTLE_SAVEGAME_SIZE + GRENADE_SAVEGAME_SIZE) as i32
        );

        let mut buf = SaveBuffer::new();
        assert!(g.save_game_save(&mut buf, &mut host));
        assert_eq!(buf.data.len(), ACTOR_SAVEGAME_SIZE + GRENADE_SAVEGAME_SIZE);

        let mut g2 = GrenadeActor::new(81);
        buf.pos = 0;
        assert!(g2.save_game_load(&mut buf, &mut host));
        assert_eq!(g2.fuse_time, 1234);
        assert!(g2.impact);
        assert!((g2.explosion_radius - 12.5).abs() < 1e-6);
        assert!((g2.fire_damage - 45.0).abs() < 1e-6);

        // Collision & Hit increment bounces when impact=true, respect ACTSTATE_NONE
        let mut cp = CollisionParams {
            actor_type: ACTOR_PLAYER,
            ..Default::default()
        };
        assert!(g2.collision(&mut cp, &mut host));
        assert_eq!(g2.bounces, 1);

        g2.act_state = ACTSTATE_NONE;
        assert!(!g2.collision(&mut cp, &mut host));
        assert_eq!(g2.bounces, 2);

        let mut hp = HitParams {
            hit_type: HIT_SHOT,
            ..Default::default()
        };
        host.events.clear();
        assert!(g2.hit(&mut hp, &mut host));
        assert_eq!(g2.bounces, 3);
        assert!(host.events.is_empty());

        g2.act_state = ACTSTATE_ACTIVE;
        assert!(g2.hit(&mut hp, &mut host));
        assert_eq!(g2.bounces, 4);
        assert!(host.events.iter().any(|e| e == "bottle_hit:0"));

        g.game_done(&mut host);
        assert!(host.events.iter().any(|e| e == "bottle_game_done"));
        assert!(host.events.iter().any(|e| e == "unlink_release:9"));
    }

    // ------------------------------------------------------------------------
    // Bridge Test Harness & Tests (7 functions)
    // ------------------------------------------------------------------------

    struct MockBridgeHost {
        names: BTreeMap<FrameId, String>,
        parents: BTreeMap<FrameId, FrameId>,
        children: BTreeMap<(FrameId, String), FrameId>,
        scene_frames: BTreeMap<String, FrameId>,
        positions: BTreeMap<FrameId, Vec3>,
        matrices: BTreeMap<FrameId, Mat4>,
        bboxes: BTreeMap<FrameId, BBox>,
        frame_volumes: BTreeMap<FrameId, Vec<LevelVolume>>,
        updated_volumes: BTreeMap<CollId, (Mat4, Mat4)>,
        moving_flagged: Vec<CollId>,
        sound_playing: bool,
        bridge_cars: i32,
        next_sound: SoundId,
        next_frame: FrameId,
        next_coll: CollId,
        parnik_def: Option<Vec<u8>>,
        events: Vec<String>,
        hits: Vec<(ActorId, HitParams)>,
    }

    impl Default for MockBridgeHost {
        fn default() -> Self {
            Self {
                names: BTreeMap::new(),
                parents: BTreeMap::new(),
                children: BTreeMap::new(),
                scene_frames: BTreeMap::new(),
                positions: BTreeMap::new(),
                matrices: BTreeMap::new(),
                bboxes: BTreeMap::new(),
                frame_volumes: BTreeMap::new(),
                updated_volumes: BTreeMap::new(),
                moving_flagged: Vec::new(),
                sound_playing: false,
                bridge_cars: 0,
                next_sound: 100,
                next_frame: 200,
                next_coll: 300,
                parnik_def: None,
                events: Vec::new(),
                hits: Vec::new(),
            }
        }
    }

    impl BridgeHost for MockBridgeHost {
        fn actor_init(&mut self, frm: Option<FrameId>) -> bool {
            frm.is_some()
        }
        fn actor_game_init(&mut self) {
            self.events.push("actor_game_init".to_string());
        }
        fn set_act_state(&mut self, state: i32) {
            self.events.push(format!("act_state:{state}"));
        }
        fn frame_name(&self, frm: FrameId) -> String {
            self.names.get(&frm).cloned().unwrap_or_default()
        }
        fn frame_parent(&self, frm: FrameId) -> Option<FrameId> {
            self.parents.get(&frm).copied()
        }
        fn find_child_frame(&self, parent: FrameId, name: &str, _flags: u32) -> Option<FrameId> {
            self.children.get(&(parent, name.to_string())).copied()
        }
        fn scene_find_frame(&self, name: &str, _flags: u32) -> Option<FrameId> {
            self.scene_frames.get(name).copied()
        }
        fn scene_primary_sector(&self) -> Option<FrameId> {
            Some(1)
        }
        fn frame_pos(&self, frm: FrameId) -> Vec3 {
            self.positions.get(&frm).copied().unwrap_or(Vec3::ZERO)
        }
        fn frame_world_matrix(&self, frm: FrameId) -> Mat4 {
            self.matrices.get(&frm).copied().unwrap_or(Mat4::IDENTITY)
        }
        fn frame_dummy_bbox(&self, frm: FrameId) -> BBox {
            self.bboxes.get(&frm).copied().unwrap_or_default()
        }
        fn frame_set_pos(&mut self, frm: FrameId, pos: Vec3) {
            self.positions.insert(frm, pos);
        }
        fn frame_set_dir(&mut self, frm: FrameId, _dir: Vec3, roll: f32) {
            self.events.push(format!("dir:{frm}:{roll:.3}"));
        }
        fn frame_set_on(&mut self, frm: FrameId, on: bool) {
            self.events.push(format!("on:{frm}:{on}"));
        }
        fn frame_update(&mut self, _frm: FrameId) {}
        fn find_colls_by_frame(&mut self, frm: FrameId) -> Vec<LevelVolume> {
            self.frame_volumes.get(&frm).cloned().unwrap_or_default()
        }
        fn set_volume_moving_flag(&mut self, vol_id: CollId, _flag: u32) {
            self.moving_flagged.push(vol_id);
        }
        fn update_volume_matrices(&mut self, vol_id: CollId, matrix: Mat4, inv_matrix: Mat4) {
            self.updated_volumes.insert(vol_id, (matrix, inv_matrix));
        }
        fn create_sound(&mut self, _desc: BridgeSoundDesc) -> SoundId {
            let id = self.next_sound;
            self.next_sound += 1;
            id
        }
        fn sound_set_on(&mut self, snd: SoundId, on: bool, _imm: bool) {
            self.events.push(format!("snd_on:{snd}:{on}"));
        }
        fn sound_construct(&mut self, snd: SoundId, table_id: u32) {
            self.events.push(format!("snd_ctor:{snd}:{table_id:#x}"));
        }
        fn sound_set_loop(&mut self, _snd: SoundId, _looping: bool) {}
        fn sound_is_playing(&self, _snd: SoundId, _flag: bool) -> bool {
            self.sound_playing
        }
        fn create_steamship_model(
            &mut self,
            _model_file: &str,
            _name: &str,
            _parent: Option<FrameId>,
        ) -> FrameId {
            let id = self.next_frame;
            self.next_frame += 1;
            id
        }
        fn create_nadparnik_coll(&mut self, _coll: BridgeDynamicColl) -> CollId {
            let id = self.next_coll;
            self.next_coll += 1;
            id
        }
        fn dyn_insert(&mut self, coll_id: CollId) {
            self.events.push(format!("dyn_insert:{coll_id}"));
        }
        fn dyn_erase(&mut self, coll_id: CollId) {
            self.events.push(format!("dyn_erase:{coll_id}"));
        }
        fn get_bridge_car_count(&self, _bridge_actor: ActorId) -> i32 {
            self.bridge_cars
        }
        fn read_parnik_def(&self) -> Option<Vec<u8>> {
            self.parnik_def.clone()
        }
        fn rnd(&mut self, max: i32) -> i32 {
            if max <= 1 {
                0
            } else {
                1
            }
        }
        fn player_set_energy_zero(&mut self, player_id: ActorId) {
            self.events.push(format!("energy_zero:{player_id}"));
        }
        fn actor_hit(&mut self, target: ActorId, params: HitParams) {
            self.hits.push((target, params));
        }
    }

    fn make_parnik_def_bytes() -> Vec<u8> {
        let mut buf = SaveBuffer::new();
        buf.write_i32(PARNIK_ROUTES as i32);
        buf.write_i32(PARNIK_NODES as i32);
        for r in 0..PARNIK_ROUTES {
            for n in 0..PARNIK_NODES {
                buf.write_f32((n as f32) * 100.0);
                buf.write_f32(0.0);
                buf.write_f32((r as f32) * 50.0);
                buf.write_f32(1.0);
                buf.write_f32(0.0);
                buf.write_f32(0.0);
            }
        }
        buf.data
    }

    #[test]
    fn bridge_init_load_data_game_init_cycle_update_save_and_collision() {
        let mut world = BridgeWorldState::new();
        let mut host = MockBridgeHost::default();
        host.names.insert(10, "R_bridge1".to_string());
        host.parents.insert(10, 1);
        host.children.insert((1, "R_bridge2".to_string()), 11);
        host.positions.insert(10, Vec3::new(0.0, 0.0, 0.0));
        host.positions.insert(11, Vec3::new(20.0, 0.0, 0.0));
        host.matrices
            .insert(10, Mat4::translation(Vec3::new(2.0, 0.0, 0.0)));
        host.matrices
            .insert(11, Mat4::translation(Vec3::new(22.0, 0.0, 0.0)));
        host.frame_volumes.insert(
            10,
            vec![LevelVolume {
                vol_id: 500,
                flags: VOLTYPE_OBB,
                matrix: Mat4::translation(Vec3::new(5.0, 0.0, 0.0)),
                inv_matrix: Mat4::translation(Vec3::new(-5.0, 0.0, 0.0)),
            }],
        );
        host.scene_frames
            .insert("watercity.RED5".to_string(), 600);
        host.scene_frames
            .insert("watercity.RED3".to_string(), 603);
        host.scene_frames
            .insert("watercity.nadparnik2".to_string(), 700);
        host.bboxes.insert(
            700,
            BBox {
                min: Vec3::new(-2.0, 0.0, -2.0),
                max: Vec3::new(2.0, 4.0, 2.0),
            },
        );
        host.parnik_def = Some(make_parnik_def_bytes());

        let mut bridge = BridgeActor::new(55);
        assert!(bridge.load_data(&mut world, &host));
        assert!((world.uzly[2][3].pos.x - 300.0).abs() < 1e-5);
        assert!((world.uzly[2][3].pos.z - 100.0).abs() < 1e-5);

        assert!(bridge.init(Some(10), &mut world, &mut host));
        assert_eq!(bridge.index, 1);
        assert_eq!(bridge.other_frame, Some(11));
        assert_eq!(world.parnik[0].route, PARNIK_NO_ROUTE);

        bridge.game_init(&mut world, &mut host);
        assert_eq!(host.moving_flagged, vec![500]);
        assert!(bridge.nadparnik_coll.is_some());
        assert!(world.parnik[0].model.is_some());

        // Trigger full state cycle: DOWN -> SIGNAL -> START -> RAISING -> UP -> LOWERING -> DOWN
        bridge.state = BRIDGE_DOWN;
        bridge.timer = 1000;
        world.bridge_need_up[1] = 1;
        bridge.ai(100, &mut world, &mut host);
        assert_eq!(bridge.state, BRIDGE_SIGNAL);
        assert_eq!(bridge.phase, 1);

        bridge.ai(5000, &mut world, &mut host);
        assert_eq!(bridge.state, BRIDGE_START);

        bridge.ai(100, &mut world, &mut host);
        assert_eq!(bridge.state, BRIDGE_RAISING);

        bridge.ai(35_000, &mut world, &mut host);
        assert_eq!(bridge.state, BRIDGE_UP);
        assert!((bridge.angle - bridge.max_angle).abs() < 1e-5);

        world.bridge_need_up[1] = 0;
        bridge.ai(15_000, &mut world, &mut host);
        assert_eq!(bridge.state, BRIDGE_LOWERING);

        // SaveGameSave writes state + timer WITHOUT advancing cursor
        let mut buf = SaveBuffer::new();
        buf.pos = 0;
        assert!(bridge.save_game_save(&mut buf));
        assert_eq!(buf.pos, 0);
        assert_eq!(buf.read_i32(), Some(BRIDGE_LOWERING));
        assert_eq!(buf.read_i32(), Some(bridge.timer));

        // Update transforms volume and blinks lights
        host.matrices
            .insert(10, Mat4::translation(Vec3::new(10.0, 0.0, 0.0)));
        bridge.blink_timer = 100;
        bridge.update(100, &mut world, &mut host);
        assert!(host.updated_volumes.contains_key(&500));
        if let Some((vol_mat, _)) = host.updated_volumes.get(&500) {
            // Original volume was at +5 when leaf was at +2 (offset +3); at leaf +10 it moves to +13
            assert!((vol_mat.m[3][0] - 13.0).abs() < 1e-4);
        }

        bridge.ai(25_000, &mut world, &mut host);
        assert_eq!(bridge.state, BRIDGE_DOWN);
        assert_eq!(bridge.phase, 7);

        // Collision with player zeroes energy and issues HIT_LANDING
        let cp = CollisionParams {
            actor_id: Some(7),
            actor_type: ACTOR_PLAYER,
            v1: Vec3::new(1.0, 2.0, 3.0),
            v2: Vec3::new(0.0, 0.0, 1.0),
            ..Default::default()
        };
        assert!(!bridge.collision(&cp, &mut host));
        assert!(host.events.iter().any(|e| e == "energy_zero:7"));
        assert_eq!(host.hits.len(), 1);
        assert_eq!(host.hits[0].1.hit_type, HIT_LANDING);
        assert_eq!(host.hits[0].1.part, HIT_PART_BODY);
        assert!((host.hits[0].1.v3.z + 1.0).abs() < 1e-6);
    }

    #[test]
    fn bridge_load_data_missing_file_defaults_to_origin_unit_x() {
        let mut world = BridgeWorldState::new();
        let host = MockBridgeHost::default();
        let bridge = BridgeActor::new(56);
        assert!(bridge.load_data(&mut world, &host));
        assert_eq!(world.uzly[0][0].pos, Vec3::ZERO);
        assert_eq!(world.uzly[0][0].dir, Vec3::UNIT_X);
        assert_eq!(world.uzly[3][6].dir, Vec3::UNIT_X);
    }

    // ------------------------------------------------------------------------
    // Detector Test Harness & Tests (8 functions)
    // ------------------------------------------------------------------------

    struct MockDetectorHost {
        mission: String,
        frame_names: BTreeMap<FrameId, String>,
        patches: Vec<ProgramPatchEntry>,
        events: Vec<String>,
    }

    impl Default for MockDetectorHost {
        fn default() -> Self {
            Self {
                mission: "missions\\01_tutorial".to_string(),
                frame_names: BTreeMap::new(),
                patches: Vec::new(),
                events: Vec::new(),
            }
        }
    }

    impl DetectorHost for MockDetectorHost {
        fn actor_duplicate_from(&mut self, src_actor: ActorId) {
            self.events.push(format!("dup_actor:{src_actor}"));
        }
        fn mission_name(&self) -> &str {
            &self.mission
        }
        fn frame_name(&self, frm: FrameId) -> Option<&str> {
            self.frame_names.get(&frm).map(String::as_str)
        }
        fn patch_entries(&self) -> &[ProgramPatchEntry] {
            &self.patches
        }
        fn call_process(&mut self, time: u32) {
            self.events.push(format!("call_process:{time}"));
        }
        fn clear_after_end(&mut self) {
            self.events.push("clear_after_end".to_string());
        }
    }

    #[test]
    fn detector_duplicate_save_load_patch_ai_decode_decompile_and_get_program() {
        let mut src = DetectorActor::new(10);
        src.frame = Some(100);
        src.human_types = 0x15;
        src.name = Some("det_script".to_string());
        src.source = Some("detector_waitforhit\nend".to_string());

        let mut host = MockDetectorHost::default();
        host.frame_names.insert(101, "det_frame".to_string());
        host.patches.push(ProgramPatchEntry {
            mission: "01_tutorial".to_string(),
            program: Some("det_script".to_string()),
            frame: Some("det_frame".to_string()),
            source: Some("patched_source".to_string()),
        });

        let mut dst = DetectorActor::new(11);
        dst.frame = Some(101);
        dst.duplicate_from(&src, &mut host);
        assert_eq!(dst.human_types, 0x15);
        assert_eq!(dst.source.as_deref(), Some("detector_waitforhit\nend"));
        assert!(host.events.iter().any(|e| e == "dup_actor:10"));

        // SaveData + LoadData roundtrip with patch override
        let mut chunk = ChunkBuffer::new();
        assert!(src.save_data(&mut chunk));
        chunk.pos = 0;
        assert!(dst.load_data(&mut chunk, &host));
        assert_eq!(dst.human_types, 0x15);
        assert_eq!(dst.name.as_deref(), Some("det_script"));
        assert_eq!(dst.source.as_deref(), Some("patched_source"));

        // DecodeInstruction & DecodeParams
        let mut len = 0usize;
        let cmd = dst.decode_instruction("detector_inrange 0, 12.5", &mut len);
        assert_eq!(cmd, CMD_DETECTOR_INRANGE);
        assert_eq!(len, "detector_inrange".len());

        let mut ins = ScriptInstruction {
            command: cmd,
            params: ScriptParams::None,
        };
        assert!(dst.decode_params("0, 12.5", &mut ins));
        assert_eq!(ins.params, ScriptParams::IntFloat(0, 12.5));

        let mut unknown_len = 99usize;
        assert_eq!(
            dst.decode_instruction("nonexistent_op 1", &mut unknown_len),
            -1
        );
        assert_eq!(unknown_len, 0);

        // DecompileCommand (no-op parity)
        let mut decomp = "keep".to_string();
        dst.decompile_command(0, &mut decomp);
        assert_eq!(decomp, "keep");

        // GetProgram + AI dispatch
        dst.get_program_mut().push(ins);
        assert_eq!(dst.get_program().len(), 1);
        assert_eq!(dst.get_program()[0].command, CMD_DETECTOR_INRANGE);

        dst.cur_command = 0;
        dst.ai(33, &mut host);
        assert!(host.events.iter().any(|e| e == "call_process:33"));

        dst.cur_command = 1;
        dst.ai(33, &mut host);
        assert!(host.events.iter().any(|e| e == "clear_after_end"));
    }
}
