#![forbid(unsafe_code)]
//! Day 2 VC6 Parity Port — World FX & Physical Prop Actors (`Game.exe`).
//!
//! Faithful pure-std behavioral ports of all 31 missing VC6-matched functions across:
//! - `game/actors/C_DropOut.cpp` (7 functions):
//!   - `C_DropOut::Init` (`0x00443b30`, RVA `0x43b30`) -> [`DropOutActor::init`]
//!   - `C_DropOut::AI` (`0x00443d80`, RVA `0x43d80`) -> [`DropOutActor::ai`]
//!   - `C_DropOut::Update` (`0x00443da0`, RVA `0x43da0`) -> [`DropOutActor::update`]
//!   - `C_DropOut::Collision` (`0x00443f60`, RVA `0x43f60`) -> [`DropOutActor::collision`]
//!   - `C_DropOut::Hit` (`0x00443fa0`, RVA `0x43fa0`) -> [`DropOutActor::hit`]
//!   - `C_DropOut::AddToCutscene` (`0x004442a0`, RVA `0x442a0`) -> [`DropOutActor::add_to_cutscene`]
//!   - `C_DropOut::RecordKey` (`0x004442c0`, RVA `0x442c0`) -> [`DropOutActor::record_key`]
//! - `game/actors/C_scatter.cpp` (7 functions):
//!   - `C_scatter::Init` (`0x0058e3f0`, RVA `0x18e3f0`) -> [`ScatterActor::init`]
//!   - `C_scatter::SaveData` (`0x0058e420`, RVA `0x18e420`) -> [`ScatterActor::save_data`]
//!   - `C_scatter::LoadData` (`0x0058e470`, RVA `0x18e470`) -> [`ScatterActor::load_data`]
//!   - `C_scatter::DuplicateFrom` (`0x0058e550`, RVA `0x18e550`) -> [`ScatterActor::duplicate_from`]
//!   - `C_scatter::GameInit` (`0x0058e590`, RVA `0x18e590`) -> [`ScatterActor::game_init`]
//!   - `C_scatter::GameDone` (`0x0058e9d0`, RVA `0x18e9d0`) -> [`ScatterActor::game_done`]
//!   - `C_scatter::AI` (`0x0058ead0`, RVA `0x18ead0`) -> [`ScatterActor::ai`]
//! - `game/actors/C_box_new.cpp` (5 functions):
//!   - `C_box_new::GameDone` (`0x00567720`, RVA `0x167720`) -> [`BoxNewActor::game_done`]
//!   - `C_box_new::SaveData` (`0x00567ab0`, RVA `0x167ab0`) -> [`BoxNewActor::save_data`]
//!   - `C_box_new::DuplicateFrom` (`0x00567c20`, RVA `0x167c20`) -> [`BoxNewActor::duplicate_from`]
//!   - `C_box_new::Collision` (`0x00567c80`, RVA `0x167c80`) -> [`BoxNewActor::collision`]
//!   - `C_box_new::Hit` (`0x00567ca0`, RVA `0x167ca0`) -> [`BoxNewActor::hit`]
//! - `game/actors/C_smoke_trail.cpp` (5 functions):
//!   - `C_smoke_trail::Init` (`0x00430830`, RVA `0x30830`) -> [`SmokeTrailActor::init`]
//!   - `C_smoke_trail::AI` (`0x004aa310`, RVA `0xaa310`) -> [`SmokeTrailActor::ai`]
//!   - `C_smoke_trail::Update` (`0x004aa380`, RVA `0xaa380`) -> [`SmokeTrailActor::update`]
//!   - `C_smoke_trail::GameInit` (`0x004aa3a0`, RVA `0xaa3a0`) -> [`SmokeTrailActor::game_init`]
//!   - `C_smoke_trail::GameDone` (`0x004aa400`, RVA `0xaa400`) -> [`SmokeTrailActor::game_done`]
//! - `game/actors/C_bottle.cpp` (3 functions):
//!   - `C_bottle::SaveGameSave` (`0x00413480`, RVA `0x13480`) -> [`BottleActor::save_game_save`]
//!   - `C_bottle::SaveGameLoad` (`0x00413560`, RVA `0x13560`) -> [`BottleActor::save_game_load`]
//!   - `C_bottle::Collision` (`0x00413840`, RVA `0x13840`) -> [`BottleActor::collision`]
//! - `game/actors/C_cartridge.cpp` (2 functions):
//!   - `C_cartridge::AI` (`0x00430850`, RVA `0x30850`) -> [`CartridgeActor::ai`]
//!   - `C_cartridge::GameInit` (`0x00430a70`, RVA `0x30a70`) -> [`CartridgeActor::game_init`]
//! - `game/actors/C_drop_in_weapon.cpp` (2 functions):
//!   - `C_drop_in_weapon::Update` (`0x00443660`, RVA `0x43660`) -> [`DropInWeaponActor::update`]
//!   - `C_drop_in_weapon::ChangeState` (`0x004436c0`, RVA `0x436c0`) -> [`DropInWeaponActor::change_state`]

use std::f32::consts::{FRAC_PI_2, PI};
use std::ops::{Add, AddAssign, Mul, MulAssign, Neg, Sub, SubAssign};

// ============================================================================
// Constants (exact Game.exe / LS3DF / mafia-re VC6 values)
// ============================================================================

/// Zero-epsilon matching LS3DF `MRG_ZERO` (`ls3df.h`).
pub const MRG_ZERO: f32 = 1.0e-8;

/// VC6 CRT `RAND_MAX` (`32767.0f`).
pub const RAND_MAX_F32: f32 = 32767.0;

// Actor type identifiers (`C_actor.h`)
pub const ACTOR_ACTOR: i32 = 1;
pub const ACTOR_PLAYER: i32 = 2;
pub const ACTOR_HUMAN: i32 = 3;
pub const ACTOR_CAR: i32 = 4;
pub const ACTOR_BOTTLE: i32 = 0x0a;
pub const ACTOR_SMOKE_TRAIL: i32 = 0x0f;
pub const ACTOR_CARTRIDGE: i32 = 0x10;
pub const ACTOR_DROP_OUT: i32 = 0x11;
pub const ACTOR_ENTITY: i32 = 0x1b;
pub const ACTOR_SCATTER: i32 = 0x1d;
pub const ACTOR_BOX_NEW: i32 = 0x23;
pub const ACTOR_DROP_IN_WEAPON: i32 = 0x25;

// Actor states (`C_actor.h`)
pub const ACTSTATE_ACTIVE: i32 = 0;
pub const ACTSTATE_INACTIVE: i32 = 1;
pub const ACTSTATE_NONE: i32 = 2;

// Actor cutscene flags (`C_actor.h`)
pub const ACTF_CUTSCENE_PLAYED: i32 = 0x1;
pub const ACTF_CUTSCENE_RECORDED: i32 = 0x2;

// Frame & visual type identifiers (`I3d_common.h`)
pub const FRAME_VISUAL: u32 = 1;
pub const FRAME_SOUND: u32 = 4;
pub const FRAME_SECTOR: u32 = 5;
pub const FRAME_MODEL: u32 = 9;
pub const I3D_VISUAL_OBJECT: u32 = 0x5f4a_424f;

// Collision masks, types, and header flags (`g_colls.h`)
pub const COLF_ALL: u32 = 0xffff_ffff;
pub const DYNCOLL_SPHERE: u32 = 0x42;
pub const DYNCOLL_SCATTER: u32 = 0x47;
pub const DYNCOLLF_UPPER: u32 = 0x2;
pub const DYNCOLLF_BOTTLE: u32 = 0x400;
pub const DYNCOLLF_DROPPED: u32 = 0x8_0000;
pub const COLLHF_DYNAMIC: u32 = 0x40;

// C_DropOut constants (`C_DropOut.h`)
pub const DROPOUT_REC_TYPE: i32 = 1;
pub const DROPOUT_REC_REST_TIME: i32 = 200;
pub const DROPOUT_ARENA_SIZE: usize = 15;
pub const DROPOUT_RECORD_SIZE: usize = 0x24;
pub const RECORDS_NO_KEY: i32 = -666;

// C_scatter constants (`C_scatter.h`, `C_scatter.cpp`)
pub const SCATTER_MODELS: usize = 7;
pub const SCATTER_DATA_SIZE: usize = 32;
pub const SCATTER_STIFFNESS_BASE: f32 = 0.25;
pub const SCATTER_STIFFNESS_RANGE: f32 = 2.0;
pub const SCATTER_COLL_Y_OFFSET: f32 = 0.2;
pub const SCATTER_COLL_RADIUS: f32 = 0.4;
pub const SCATTER_DAMPING: f32 = 0.93;
pub const SCATTER_SPRING_K: f32 = 20.0;

// C_box_new constants (`C_box_new.h`, `C_box_new.cpp`)
pub const BOX_NEW_DATA_VERSION: u8 = 2;
pub const BOX_NEW_DATA_SIZE: usize = 31;

// C_bottle / C_smoke_trail / C_cartridge constants
pub const ACTOR_SAVEGAME_VERSION: u8 = 3;
pub const ACTOR_SAVEGAME_SIZE: usize = 0x0d;
pub const BOTTLE_SAVEGAME_VERSION: u8 = 1;
pub const BOTTLE_SAVEGAME_SIZE: usize = 0x53;
pub const BOTTLE_TOTAL_SAVEGAME_SIZE: usize = ACTOR_SAVEGAME_SIZE + BOTTLE_SAVEGAME_SIZE;
pub const BOTTLE_FALL_SPEED_LIMIT: f32 = 50.0;
pub const BOTTLE_DEFAULT_BOUNCE: f32 = 0.4;
pub const BOTTLE_IMPULSE_OFFSET: f32 = 0.01;
pub const BOTTLE_REST_SPEED_LIMIT: f32 = 3.0;
pub const BOTTLE_REST_FLOOR_ANGLE: f64 = 0.5;
pub const SMOKE_TRAIL_RADIUS: f32 = 0.1;
pub const CARTRIDGE_RADIUS: f32 = 0.1;
pub const CARTRIDGE_SOUNDS: usize = 3;
pub const CARTRIDGE_MAX_BOUNCES: i32 = 15;
pub const CARTRIDGE_DONE_SPEED: f32 = 0.01;
pub const CARTRIDGE_SOUND_DIST_SQ: f32 = 100.0;

// C_drop_in_weapon constants (`C_drop_in_weapon.cpp`, `tools.h`, `g_material.h`)
pub const GAMEITEM_NONE: u16 = 0;
pub const USINGF_DELETE: u32 = 0x1;
pub const USINGF_FRAME: u32 = 0x2;
pub const DROP_IN_WEAPON_USING_Y_OFFSET: f32 = 0.4;
pub const DROP_IN_WEAPON_USING_RADIUS_SQ: f32 = 0.5;

/// Opaque safe identifiers for actors, frames, sounds, and using objects.
pub type ActorId = u32;
pub type FrameId = u32;
pub type SoundId = u32;
pub type UsingObjectId = u32;

// ============================================================================
// Self-Contained LS3DF Math & Geometry Types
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

    /// Exact `S_vector::Magnitude` (`I3d_math.h:269`).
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

    /// Exact `S_vector::Normalize` (`I3d_math.h:340`).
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

    /// Angle in radians between two vectors matching `S_vector::AngleTo`.
    #[inline]
    pub fn angle_to(self, other: Self) -> f32 {
        let denom = self.magnitude() * other.magnitude();
        if denom < MRG_ZERO {
            return 0.0;
        }
        (self.dot(other) / denom).clamp(-1.0, 1.0).acos()
    }

    /// Component-wise vector product matching `S_vector::operator*(const S_vector&)`.
    #[inline]
    pub fn mul_component(self, other: Self) -> Self {
        Self {
            x: self.x * other.x,
            y: self.y * other.y,
            z: self.z * other.z,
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

/// Quaternion matching LS3DF `S_quat` (`w, x, y, z` or `(s, v)`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Quat {
    pub w: f32,
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

impl Default for Quat {
    fn default() -> Self {
        Self::IDENTITY
    }
}

impl Quat {
    pub const IDENTITY: Self = Self {
        w: 1.0,
        x: 0.0,
        y: 0.0,
        z: 0.0,
    };

    #[inline]
    pub const fn new(w: f32, x: f32, y: f32, z: f32) -> Self {
        Self { w, x, y, z }
    }

    /// Construct axis-angle quaternion matching `S_quat::Make(axis, angle)`.
    #[inline]
    pub fn from_axis_angle(mut axis: Vec3, angle: f32) -> Self {
        axis.normalize();
        let half = angle * 0.5;
        let (s, c) = half.sin_cos();
        Self {
            w: c,
            x: axis.x * s,
            y: axis.y * s,
            z: axis.z * s,
        }
    }

    /// Row-major 3x3 rotation matrix matching `S_quat::RotationMatrix()` for row vectors `v * m`.
    #[inline]
    pub fn rotation_matrix(self) -> Mat3 {
        let xx = self.x * self.x;
        let yy = self.y * self.y;
        let zz = self.z * self.z;
        let xy = self.x * self.y;
        let xz = self.x * self.z;
        let yz = self.y * self.z;
        let wx = self.w * self.x;
        let wy = self.w * self.y;
        let wz = self.w * self.z;

        Mat3 {
            rows: [
                Vec3::new(1.0 - 2.0 * (yy + zz), 2.0 * (xy + wz), 2.0 * (xz - wy)),
                Vec3::new(2.0 * (xy - wz), 1.0 - 2.0 * (xx + zz), 2.0 * (yz + wx)),
                Vec3::new(2.0 * (xz + wy), 2.0 * (yz - wx), 1.0 - 2.0 * (xx + yy)),
            ],
        }
    }
}

/// Row-major 3x3 linear basis matrix (`S_matrix` without translation row).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Mat3 {
    pub rows: [Vec3; 3],
}

impl Default for Mat3 {
    fn default() -> Self {
        Self::IDENTITY
    }
}

impl Mat3 {
    pub const IDENTITY: Self = Self {
        rows: [Vec3::UNIT_X, Vec3::UNIT_Y, Vec3::UNIT_Z],
    };

    /// Row-vector transform `v * m` matching LS3DF `S_vector::operator*(const S_matrix&)`.
    #[inline]
    pub fn mul_row_vec(self, v: Vec3) -> Vec3 {
        Vec3::new(
            v.x * self.rows[0].x + v.y * self.rows[1].x + v.z * self.rows[2].x,
            v.x * self.rows[0].y + v.y * self.rows[1].y + v.z * self.rows[2].y,
            v.x * self.rows[0].z + v.y * self.rows[1].z + v.z * self.rows[2].z,
        )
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

// ============================================================================
// Deterministic VC6 RNG & Binary Chunk / Savegame Serialization
// ============================================================================

/// Random number source matching VC6 `rand()` (`0..=32767`) and `rnd()` (`[0.0, 1.0]`).
pub trait RandomSource {
    fn next_rand(&mut self) -> i32;

    #[inline]
    fn next_unit(&mut self) -> f32 {
        self.next_rand() as f32 / RAND_MAX_F32
    }
}

/// Exact VC6 MSVCRT linear congruential generator (`srand` / `rand`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MsvcrtRng {
    state: u32,
}

impl MsvcrtRng {
    pub const fn new(seed: u32) -> Self {
        Self { state: seed }
    }
}

impl Default for MsvcrtRng {
    fn default() -> Self {
        Self::new(1)
    }
}

impl RandomSource for MsvcrtRng {
    #[inline]
    fn next_rand(&mut self) -> i32 {
        self.state = self.state.wrapping_mul(214_013).wrapping_add(2_531_011);
        ((self.state >> 16) & 0x7fff) as i32
    }
}

/// Safe binary buffer mirroring `C_chunk` writes and reads (`C_scatter`, `C_box_new`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ChunkBuffer {
    bytes: Vec<u8>,
    cursor: usize,
}

impl ChunkBuffer {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn from_bytes(bytes: Vec<u8>) -> Self {
        Self { bytes, cursor: 0 }
    }

    pub fn as_bytes(&self) -> &[u8] {
        &self.bytes
    }

    pub fn cursor(&self) -> usize {
        self.cursor
    }

    pub fn remaining(&self) -> usize {
        self.bytes.len().saturating_sub(self.cursor)
    }

    pub fn rewind(&mut self) {
        self.cursor = 0;
    }

    pub fn write_u8(&mut self, v: u8) {
        self.bytes.push(v);
    }

    pub fn write_bool(&mut self, v: bool) {
        self.bytes.push(u8::from(v));
    }

    pub fn write_u32(&mut self, v: u32) {
        self.bytes.extend_from_slice(&v.to_le_bytes());
    }

    pub fn write_i32(&mut self, v: i32) {
        self.bytes.extend_from_slice(&v.to_le_bytes());
    }

    pub fn write_f32(&mut self, v: f32) {
        self.bytes.extend_from_slice(&v.to_le_bytes());
    }

    pub fn write_vec3(&mut self, v: Vec3) {
        self.write_f32(v.x);
        self.write_f32(v.y);
        self.write_f32(v.z);
    }

    pub fn read_u8(&mut self) -> Option<u8> {
        let b = *self.bytes.get(self.cursor)?;
        self.cursor += 1;
        Some(b)
    }

    pub fn read_bool(&mut self) -> Option<bool> {
        self.read_u8().map(|b| b != 0)
    }

    pub fn read_u32(&mut self) -> Option<u32> {
        let end = self.cursor.checked_add(4)?;
        let slice = self.bytes.get(self.cursor..end)?;
        let arr: [u8; 4] = slice.try_into().ok()?;
        self.cursor = end;
        Some(u32::from_le_bytes(arr))
    }

    pub fn read_i32(&mut self) -> Option<i32> {
        let end = self.cursor.checked_add(4)?;
        let slice = self.bytes.get(self.cursor..end)?;
        let arr: [u8; 4] = slice.try_into().ok()?;
        self.cursor = end;
        Some(i32::from_le_bytes(arr))
    }

    pub fn read_f32(&mut self) -> Option<f32> {
        let end = self.cursor.checked_add(4)?;
        let slice = self.bytes.get(self.cursor..end)?;
        let arr: [u8; 4] = slice.try_into().ok()?;
        self.cursor = end;
        Some(f32::from_le_bytes(arr))
    }

    pub fn read_vec3(&mut self) -> Option<Vec3> {
        let x = self.read_f32()?;
        let y = self.read_f32()?;
        let z = self.read_f32()?;
        Some(Vec3::new(x, y, z))
    }
}

// ============================================================================
// Shared Actor Base, Collision, Hit, Inventory & Using-Object Types
// ============================================================================

/// Dynamic collision descriptor matching `tDynamicCollObject` (`g_colls.h`).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct DynCollObject {
    pub coll_type: u32,
    pub frame: Option<FrameId>,
    pub flags: u32,
    pub bsphere: BSphere,
    pub owner: Option<ActorId>,
}

/// Line-test hit descriptor matching `g_collision_header` + hit outputs.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct LineHitResult {
    pub hit_pos: Vec3,
    pub normal: Vec3,
    pub flags: u32,
    pub material: u8,
    pub owner: Option<ActorId>,
}

/// Bundled collision callback arguments matching `C_actor::Collision`.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct CollisionEvent {
    pub other_actor: ActorId,
    pub other_actor_type: i32,
    pub v1: Vec3,
    pub v2: Vec3,
    pub v3: Vec3,
    pub force: f32,
    pub frame: Option<FrameId>,
}

/// Bundled hit callback arguments matching `C_actor::Hit`.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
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

/// Shared base actor state matching `C_actor` (`C_actor.h`).
#[derive(Debug, Clone, PartialEq)]
pub struct ActorBase {
    pub id: ActorId,
    pub actor_type: i32,
    pub number: i32,
    pub act_state: i32,
    pub act_flags: i32,
    pub act_state_changed: bool,
    pub pos: Vec3,
    pub dir: Vec3,
    pub alive: bool,
    pub dead: bool,
    pub rendered: bool,
    pub not_saved: bool,
    pub unknown_6d: bool,
    pub frame: Option<FrameId>,
}

impl ActorBase {
    pub fn new(id: ActorId, actor_type: i32) -> Self {
        Self {
            id,
            actor_type,
            number: 0,
            act_state: ACTSTATE_ACTIVE,
            act_flags: 0,
            act_state_changed: false,
            pos: Vec3::ZERO,
            dir: Vec3::UNIT_Z,
            alive: false,
            dead: false,
            rendered: false,
            not_saved: false,
            unknown_6d: false,
            frame: None,
        }
    }

    /// Exact `C_actor::SetActState` (`C_actor.cpp:1337`): an actor in `ACTSTATE_NONE`
    /// stays in `ACTSTATE_NONE` until `Rebirth`.
    pub fn set_act_state(&mut self, state: i32) {
        if self.act_state == ACTSTATE_NONE || self.act_state == state {
            return;
        }
        self.act_state_changed = true;
        self.act_state = state;
    }

    /// Exact `C_actor::SaveGameSave` (`C_actor.cpp:1165`) for non-car actors (`0x0d` bytes).
    pub fn save_game_save(&self, out: &mut ChunkBuffer, frame_is_on: bool) -> bool {
        out.write_u8(ACTOR_SAVEGAME_VERSION);
        out.write_u8(self.act_state as u8);
        out.write_i32(self.number);
        out.write_bool(self.alive);
        out.write_bool(self.dead);
        out.write_bool(self.frame.is_some() && frame_is_on);
        out.write_i32(0); // num_models = 0 for non-car actors
        true
    }

    /// Exact `C_actor::SaveGameLoad` (`C_actor.cpp:1221`) for non-car actors (`0x0d` bytes).
    pub fn save_game_load(&mut self, input: &mut ChunkBuffer) -> Option<bool> {
        if input.remaining() < ACTOR_SAVEGAME_SIZE {
            return None;
        }
        let version = input.read_u8()?;
        if version != ACTOR_SAVEGAME_VERSION {
            return None;
        }
        let state = i32::from(input.read_u8()?);
        let number = input.read_i32()?;
        let alive = input.read_bool()?;
        let dead = input.read_bool()?;
        let frame_on = input.read_bool()?;
        let _num_models = input.read_i32()?;

        self.number = number;
        self.dead = dead;
        self.alive = alive;
        self.set_act_state(state);
        Some(frame_on)
    }
}

/// Carried/dropped weapon or box item matching `S_GameItem` (`g_inventory.h`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct GameItem {
    pub id: u16,
    pub clip_out: u16,
    pub ammo_loaded: i32,
    pub ammo_spare: i32,
    pub using_object: Option<UsingObjectId>,
}

/// Interactive using-object descriptor matching `C_using_object::S_using_object` (`tools.h`).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct UsingObject {
    pub id: UsingObjectId,
    pub pos: Vec3,
    pub radius_sq: f32,
    pub has_matrix: bool,
    pub flags: u32,
    pub frame: Option<FrameId>,
    pub actor: Option<ActorId>,
    pub item: GameItem,
}

/// Material sound lookup entry (`S_material_def::cartridge_sound`, `shell_sound`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct MaterialSoundEntry {
    pub cartridge_sound: i32,
    pub shell_sound: i32,
}

// ============================================================================
// 1. C_DropOut (game/actors/C_DropOut.cpp — 7 functions)
// ============================================================================

/// Cutscene keyframe record matching `S_dropout_record` (`0x24` bytes, `C_DropOut.h:34`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DropoutRecord {
    pub time: i32,
    pub rec_type: i32,
    pub pos: Vec3,
    pub rot: Quat,
}

/// Cutscene record stream backing `C_DropOut::RecordKey`.
#[derive(Debug, Clone, PartialEq)]
pub struct DropoutRecords {
    pub entries: Vec<DropoutRecord>,
    pub last_key_time: i32,
}

impl Default for DropoutRecords {
    fn default() -> Self {
        Self::new()
    }
}

impl DropoutRecords {
    pub fn new() -> Self {
        Self {
            entries: Vec::new(),
            last_key_time: RECORDS_NO_KEY,
        }
    }

    pub fn current(&self) -> Option<&DropoutRecord> {
        self.entries.last()
    }

    pub fn push(&mut self, record: DropoutRecord) {
        self.last_key_time = record.time;
        self.entries.push(record);
    }
}

/// Host environment required by `DropOutActor`.
pub trait DropOutHost {
    fn create_visual(&mut self, visual_type: u32) -> FrameId;
    fn duplicate_frame(&mut self, dst: FrameId, src: FrameId);
    fn set_frame_on(&mut self, frame: FrameId, on: bool);
    fn frame_world_pos(&self, frame: FrameId) -> Vec3;
    fn frame_world_rot(&self, frame: FrameId) -> Quat;
    fn frame_world_scale(&self, frame: FrameId) -> Vec3;
    fn frame_local_pos(&self, frame: FrameId) -> Vec3;
    fn frame_local_rot(&self, frame: FrameId) -> Quat;
    fn set_frame_pos(&mut self, frame: FrameId, pos: Vec3);
    fn set_frame_rot(&mut self, frame: FrameId, rot: Quat);
    fn set_frame_scale(&mut self, frame: FrameId, scale: Vec3);
    fn set_frame_sector(&mut self, frame: FrameId);
    fn update_frame(&mut self, frame: FrameId);
    fn link_frame_to(&mut self, frame: FrameId, parent: Option<FrameId>, flags: u32);
    fn release_frame(&mut self, frame: FrameId);
    fn phthing_init(&mut self, frame: FrameId) -> bool;
    fn phthing_ai(&mut self, time: u32);
    fn phthing_update(&mut self, time: u32);
    fn phthing_collision(&mut self, event: &CollisionEvent) -> bool;
    fn phthing_hit(&mut self, event: &HitEvent) -> bool;
    fn cutscene_add_actor(&mut self, actor: ActorId, size1: usize, size2: usize, size3: usize);
}

/// Detached vehicle part actor (`C_DropOut`, `C_DropOut.cpp`).
#[derive(Debug, Clone, PartialEq)]
pub struct DropOutActor {
    pub base: ActorBase,
    pub kind: i32,
    pub fading: bool,
    pub records: DropoutRecords,
}

impl DropOutActor {
    pub fn new(id: ActorId) -> Self {
        Self {
            base: ActorBase::new(id, ACTOR_DROP_OUT),
            kind: 0,
            fading: false,
            records: DropoutRecords::new(),
        }
    }

    /// `C_DropOut::Init` (`0x00443b30`, RVA `0x43b30`, `C_DropOut.cpp:53`).
    ///
    /// Allocates a new `I3D_VISUAL_OBJECT`, duplicates `src_frame`, copies its world
    /// transform into the scene sector, updates it, and initializes `C_PhThing`.
    /// On base failure, unlinks and releases the visual and returns `false`.
    pub fn init<H: DropOutHost>(&mut self, src_frame: FrameId, host: &mut H) -> bool {
        let new_frame = host.create_visual(I3D_VISUAL_OBJECT);
        self.base.frame = Some(new_frame);
        host.duplicate_frame(new_frame, src_frame);
        host.set_frame_on(new_frame, true);
        let world_pos = host.frame_world_pos(src_frame);
        host.set_frame_pos(new_frame, world_pos);
        let world_rot = host.frame_world_rot(src_frame);
        host.set_frame_rot(new_frame, world_rot);
        let world_scale = host.frame_world_scale(src_frame);
        host.set_frame_scale(new_frame, world_scale);
        host.set_frame_sector(new_frame);
        host.update_frame(new_frame);
        if !host.phthing_init(new_frame) {
            host.link_frame_to(new_frame, None, 0);
            host.release_frame(new_frame);
            return false;
        }
        true
    }

    /// `C_DropOut::AI` (`0x00443d80`, RVA `0x43d80`, `C_DropOut.cpp:96`).
    pub fn ai<H: DropOutHost>(&mut self, time: u32, host: &mut H) {
        if !self.fading {
            host.phthing_ai(time);
        } else {
            self.base.set_act_state(ACTSTATE_NONE);
        }
    }

    /// `C_DropOut::Update` (`0x00443da0`, RVA `0x43da0`, `C_DropOut.cpp:105`).
    pub fn update<H: DropOutHost>(&mut self, time: u32, host: &mut H) {
        if !self.fading {
            host.phthing_update(time);
        } else {
            self.base.set_act_state(ACTSTATE_NONE);
        }
    }

    /// `C_DropOut::Collision` (`0x00443f60`, RVA `0x43f60`, `C_DropOut.cpp:181`).
    pub fn collision<H: DropOutHost>(&mut self, event: &CollisionEvent, host: &mut H) -> bool {
        if !self.fading {
            let _ = host.phthing_collision(event);
        } else {
            self.base.set_act_state(ACTSTATE_NONE);
        }
        true
    }

    /// `C_DropOut::Hit` (`0x00443fa0`, RVA `0x43fa0`, `C_DropOut.cpp:192`).
    pub fn hit<H: DropOutHost>(&mut self, event: &HitEvent, host: &mut H) -> bool {
        if !self.fading {
            let _ = host.phthing_hit(event);
        } else {
            self.base.set_act_state(ACTSTATE_NONE);
        }
        true
    }

    /// `C_DropOut::AddToCutscene` (`0x004442a0`, RVA `0x442a0`, `C_DropOut.cpp:233`).
    pub fn add_to_cutscene<H: DropOutHost>(&self, host: &mut H) -> bool {
        host.cutscene_add_actor(
            self.base.id,
            DROPOUT_RECORD_SIZE,
            DROPOUT_RECORD_SIZE,
            DROPOUT_RECORD_SIZE,
        );
        true
    }

    /// `C_DropOut::RecordKey` (`0x004442c0`, RVA `0x442c0`, `C_DropOut.cpp:243`).
    ///
    /// Records the frame's local pose when the record buffer is empty, when active,
    /// or every `DROPOUT_REC_REST_TIME` (200 ms) while inactive (locking pose to the
    /// last recorded key while at rest). Returns `DROPOUT_REC_TYPE` (1) or `-1`.
    pub fn record_key<H: DropOutHost>(&mut self, time: i32, host: &H) -> i32 {
        let mut pos = self
            .base
            .frame
            .map(|f| host.frame_local_pos(f))
            .unwrap_or(Vec3::ZERO);
        let mut rot = self
            .base
            .frame
            .map(|f| host.frame_local_rot(f))
            .unwrap_or(Quat::IDENTITY);

        let should_record = if let Some(cur) = self.records.current().copied() {
            let elapsed = i64::from(time) - i64::from(self.records.last_key_time);
            let force = self.base.act_state != ACTSTATE_INACTIVE
                || elapsed >= i64::from(DROPOUT_REC_REST_TIME);
            if self.base.act_state == ACTSTATE_INACTIVE {
                pos = cur.pos;
                rot = cur.rot;
            }
            force
        } else {
            true
        };

        if should_record {
            self.records.push(DropoutRecord {
                time,
                rec_type: DROPOUT_REC_TYPE,
                pos,
                rot,
            });
            return DROPOUT_REC_TYPE;
        }
        -1
    }
}

// ============================================================================
// 2. C_scatter (game/actors/C_scatter.cpp — 7 functions)
// ============================================================================

/// Individual scattered foliage/prop instance matching `S_scatter_object` (`C_scatter.h:15`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ScatterObject {
    pub coll: DynCollObject,
    pub dir: Vec3,
    pub last_dir: Vec3,
    pub force: Vec3,
    pub stiffness: f32,
    pub frame: FrameId,
}

impl ScatterObject {
    pub fn new(frame: FrameId) -> Self {
        Self {
            coll: DynCollObject::default(),
            dir: Vec3::ZERO,
            last_dir: Vec3::ZERO,
            force: Vec3::ZERO,
            stiffness: 0.0,
            frame,
        }
    }
}

/// Host environment required by `ScatterActor`.
pub trait ScatterHost {
    fn frame_type(&self, frame: FrameId) -> u32;
    fn actor_init(&mut self, actor: ActorId, frame: FrameId) -> bool;
    fn actor_duplicate_from(&mut self, dst: ActorId, src: ActorId);
    fn actor_game_init(&mut self, base: &mut ActorBase);
    fn actor_game_done(&mut self, base: &mut ActorBase);
    fn frame_num_children(&self, frame: FrameId) -> usize;
    fn frame_get_child(&self, frame: FrameId, index: usize) -> Option<FrameId>;
    fn frame_add_ref(&mut self, frame: FrameId);
    fn create_visual(&mut self, visual_type: u32) -> FrameId;
    fn duplicate_frame(&mut self, dst: FrameId, src: FrameId);
    fn link_frame_to(&mut self, frame: FrameId, parent: Option<FrameId>, flags: u32);
    fn frame_world_pos(&self, frame: FrameId) -> Vec3;
    fn set_frame_pos(&mut self, frame: FrameId, pos: Vec3);
    fn set_frame_dir(&mut self, frame: FrameId, dir: Vec3, roll: f32);
    fn set_frame_dir1(&mut self, frame: FrameId, dir: Vec3, up: Vec3);
    fn update_frame(&mut self, frame: FrameId);
    fn release_frame(&mut self, frame: FrameId);
    fn debustize_frame(&mut self, frame: FrameId);
    fn test_line_v(
        &mut self,
        from: Vec3,
        dir: Vec3,
        flags: u32,
        flags2: u32,
    ) -> Option<LineHitResult>;
    fn dyn_insert(&mut self, coll: &DynCollObject);
    fn dyn_erase(&mut self, coll: &DynCollObject);
}

/// Scattered interactive foliage/props actor (`C_scatter`, `C_scatter.cpp`).
#[derive(Debug, Clone, PartialEq)]
pub struct ScatterActor {
    pub base: ActorBase,
    pub objects: Vec<ScatterObject>,
    pub radius: f32,
    pub counts: [u32; SCATTER_MODELS],
}

impl ScatterActor {
    pub fn new(id: ActorId) -> Self {
        Self {
            base: ActorBase::new(id, ACTOR_SCATTER),
            objects: Vec::new(),
            radius: 1.0,
            counts: [0; SCATTER_MODELS],
        }
    }

    /// `C_scatter::Init` (`0x0058e3f0`, RVA `0x18e3f0`, `C_scatter.cpp:29`).
    ///
    /// Accepts only a non-null `FRAME_MODEL` frame and delegates to `C_actor::Init`.
    pub fn init<H: ScatterHost>(&mut self, frame: Option<FrameId>, host: &mut H) -> bool {
        let Some(frm) = frame else {
            return false;
        };
        if host.frame_type(frm) != FRAME_MODEL {
            return false;
        }
        if host.actor_init(self.base.id, frm) {
            self.base.frame = Some(frm);
            true
        } else {
            false
        }
    }

    /// `C_scatter::SaveData` (`0x0058e420`, RVA `0x18e420`, `C_scatter.cpp:40`).
    ///
    /// Writes `radius` (`f32` LE) followed by `counts` (`[u32; 7]` LE, total 32 bytes).
    pub fn save_data(&self, chunk: &mut ChunkBuffer) -> bool {
        chunk.write_f32(self.radius);
        for &count in &self.counts {
            chunk.write_u32(count);
        }
        true
    }

    /// `C_scatter::LoadData` (`0x0058e470`, RVA `0x18e470`, `C_scatter.cpp:48`).
    ///
    /// Reads `radius` (`f32` LE) followed by `counts` (`[u32; 7]` LE).
    pub fn load_data(&mut self, chunk: &mut ChunkBuffer) -> bool {
        if chunk.remaining() < SCATTER_DATA_SIZE {
            return false;
        }
        let Some(radius) = chunk.read_f32() else {
            return false;
        };
        let mut counts = [0u32; SCATTER_MODELS];
        for slot in &mut counts {
            let Some(c) = chunk.read_u32() else {
                return false;
            };
            *slot = c;
        }
        self.radius = radius;
        self.counts = counts;
        true
    }

    /// `C_scatter::DuplicateFrom` (`0x0058e550`, RVA `0x18e550`, `C_scatter.cpp:56`).
    pub fn duplicate_from<H: ScatterHost>(&mut self, src: &Self, host: &mut H) {
        host.actor_duplicate_from(self.base.id, src.base.id);
        self.radius = src.radius;
        self.counts = src.counts;
    }

    /// `C_scatter::GameInit` (`0x0058e590`, RVA `0x18e590`, `C_scatter.cpp:69`).
    ///
    /// Instantiates `counts[i]` copies of each of the first `SCATTER_MODELS` visual children,
    /// scatters them uniformly within `radius`, snaps each to ground via a `[+1, -2]` vertical
    /// line test, assigns random spring stiffness `[0.25, 2.25]`, registers a `DYNCOLL_SCATTER`
    /// sphere (`+0.2` Y, radius `0.4`), and debustizes each frame.
    pub fn game_init<H: ScatterHost, R: RandomSource>(&mut self, host: &mut H, rng: &mut R) {
        host.actor_game_init(&mut self.base);
        self.base.not_saved = true;

        let Some(frame) = self.base.frame else {
            return;
        };
        host.set_frame_dir(frame, Vec3::UNIT_Z, 0.0);
        host.update_frame(frame);

        let num_children = host.frame_num_children(frame);
        let mut vis = [None; SCATTER_MODELS];
        for (i, slot) in vis.iter_mut().enumerate() {
            if self.counts[i] == 0 || i >= num_children {
                continue;
            }
            let Some(child) = host.frame_get_child(frame, i) else {
                continue;
            };
            if host.frame_type(child) == FRAME_VISUAL {
                *slot = Some(child);
            }
        }

        for (i, &count) in self.counts.iter().enumerate() {
            if count == 0 {
                continue;
            }
            let Some(base_vis) = vis[i] else {
                continue;
            };

            host.frame_add_ref(base_vis);
            self.objects.push(ScatterObject::new(base_vis));

            for _ in 1..count {
                let cloned = host.create_visual(I3D_VISUAL_OBJECT);
                host.duplicate_frame(cloned, base_vis);
                host.link_frame_to(cloned, Some(frame), 0);
                self.objects.push(ScatterObject::new(cloned));
            }
        }

        let owner_id = self.base.id;
        for obj in &mut self.objects {
            let angle = (rng.next_rand() as f32) * (2.0 * PI / RAND_MAX_F32);
            let dist = ((rng.next_rand() as f32) * (1.0 / RAND_MAX_F32)).sqrt() * self.radius;
            let mut pos = Vec3::new(angle.sin() * dist, 0.0, angle.cos() * dist);
            pos += host.frame_world_pos(frame);

            if let Some(hit) = host.test_line_v(
                Vec3::new(pos.x, pos.y + 1.0, pos.z),
                Vec3::new(0.0, -2.0, 0.0),
                0,
                0,
            ) {
                pos = hit.hit_pos;
            }

            pos -= host.frame_world_pos(frame);
            host.set_frame_pos(obj.frame, pos);
            host.update_frame(obj.frame);

            obj.stiffness = SCATTER_STIFFNESS_BASE
                + (rng.next_rand() as f32) * (SCATTER_STIFFNESS_RANGE / RAND_MAX_F32);
            obj.coll.coll_type = DYNCOLL_SCATTER;
            obj.coll.owner = Some(owner_id);
            let center = host.frame_world_pos(obj.frame);
            obj.coll.bsphere = BSphere {
                pos: Vec3::new(center.x, center.y + SCATTER_COLL_Y_OFFSET, center.z),
                radius: SCATTER_COLL_RADIUS,
            };
            host.dyn_insert(&obj.coll);
            host.debustize_frame(obj.frame);
        }
    }

    /// `C_scatter::GameDone` (`0x0058e9d0`, RVA `0x18e9d0`, `C_scatter.cpp:149`).
    pub fn game_done<H: ScatterHost>(&mut self, host: &mut H) {
        host.actor_game_done(&mut self.base);
        for obj in &self.objects {
            host.dyn_erase(&obj.coll);
            host.release_frame(obj.frame);
        }
        self.objects.clear();
    }

    /// `C_scatter::AI` (`0x0058ead0`, RVA `0x18ead0`, `C_scatter.cpp:186`).
    ///
    /// Damped Verlet lean step with spring return `-dir * 20.0 * stiffness` and frame
    /// orientation built from `forward = up × (0, 0, 1)`, `right = forward × up`.
    pub fn ai<H: ScatterHost>(&mut self, time: u32, host: &mut H) {
        let dt = time as f32 * 0.001;
        for obj in &mut self.objects {
            let prev = obj.dir;
            obj.dir += (obj.dir - obj.last_dir) * SCATTER_DAMPING + obj.force * dt * dt;
            obj.last_dir = prev;
            obj.force = -obj.dir * SCATTER_SPRING_K * obj.stiffness;
            obj.dir.y = 1.0;
            let up = Vec3::new(obj.dir.x, 1.0, obj.dir.z);
            let forward = up.cross(Vec3::UNIT_Z);
            let right = forward.cross(up);
            host.set_frame_dir1(obj.frame, right, up);
            host.update_frame(obj.frame);
        }
    }
}

// ============================================================================
// 3. C_box_new (game/actors/C_box_new.cpp — 5 functions)
// ============================================================================

/// Host environment required by `BoxNewActor`.
pub trait BoxNewHost {
    fn phthing_game_done(&mut self, base: &mut ActorBase);
    fn phthing_duplicate_from(&mut self, dst: ActorId, src: ActorId);
    fn phthing_collision(&mut self, event: &CollisionEvent) -> bool;
    fn phthing_hit(&mut self, event: &HitEvent) -> bool;
}

/// Physical scene prop (box or wheel) actor (`C_box_new`, `C_box_new.cpp`).
#[derive(Debug, Clone, PartialEq)]
pub struct BoxNewActor {
    pub base: ActorBase,
    pub is_box: bool,
    pub radius: f32,
    pub width: f32,
    pub weight: f32,
    pub friction: f32,
    pub rolling_friction: f32,
    pub hit: bool,
    // Inherited `C_PhThing` fields serialized by `C_box_new::SaveData`
    pub hit_sound: i32,
    pub hit_sound_restart: bool,
    pub material: i32,
}

impl BoxNewActor {
    pub fn new(id: ActorId) -> Self {
        Self {
            base: ActorBase::new(id, ACTOR_BOX_NEW),
            is_box: true,
            radius: 1.0,
            width: 1.0,
            weight: 10.0,
            friction: 0.5,
            rolling_friction: 0.01,
            hit: false,
            hit_sound: -1,
            hit_sound_restart: true,
            material: -1,
        }
    }

    /// `C_box_new::GameDone` (`0x00567720`, RVA `0x167720`, `C_box_new.cpp:77`).
    pub fn game_done<H: BoxNewHost>(&mut self, host: &mut H) {
        host.phthing_game_done(&mut self.base);
    }

    /// `C_box_new::SaveData` (`0x00567ab0`, RVA `0x167ab0`, `C_box_new.cpp:128`).
    ///
    /// Writes version 2 (`BOX_NEW_DATA_VERSION`) and all 9 fields (31 bytes total).
    pub fn save_data(&self, chunk: &mut ChunkBuffer) -> bool {
        chunk.write_u8(BOX_NEW_DATA_VERSION);
        chunk.write_bool(self.is_box);
        chunk.write_f32(self.radius);
        chunk.write_f32(self.width);
        chunk.write_f32(self.weight);
        chunk.write_f32(self.friction);
        chunk.write_f32(self.rolling_friction);
        chunk.write_i32(self.hit_sound);
        chunk.write_bool(self.hit_sound_restart);
        chunk.write_i32(self.material);
        true
    }

    /// `C_box_new::DuplicateFrom` (`0x00567c20`, RVA `0x167c20`, `C_box_new.cpp:146`).
    pub fn duplicate_from<H: BoxNewHost>(&mut self, src: &Self, host: &mut H) {
        host.phthing_duplicate_from(self.base.id, src.base.id);
        self.is_box = src.is_box;
        self.radius = src.radius;
        self.width = src.width;
        self.weight = src.weight;
        self.friction = src.friction;
        self.rolling_friction = src.rolling_friction;
    }

    /// `C_box_new::Collision` (`0x00567c80`, RVA `0x167c80`, `C_box_new.cpp:159`).
    pub fn collision<H: BoxNewHost>(&mut self, event: &CollisionEvent, host: &mut H) -> bool {
        self.hit = true;
        host.phthing_collision(event)
    }

    /// `C_box_new::Hit` (`0x00567ca0`, RVA `0x167ca0`, `C_box_new.cpp:167`).
    pub fn hit<H: BoxNewHost>(&mut self, event: &HitEvent, host: &mut H) -> bool {
        self.hit = true;
        host.phthing_hit(event)
    }
}

// ============================================================================
// 4. C_bottle (game/actors/C_bottle.cpp — 3 missing functions + base runtime)
// ============================================================================

/// Host environment required by `BottleActor`, `SmokeTrailActor`, and `CartridgeActor`.
pub trait BottleWorldHost {
    fn actor_init(&mut self, actor: ActorId, frame: FrameId) -> bool;
    fn actor_game_init(&mut self, base: &mut ActorBase);
    fn actor_game_done(&mut self, base: &mut ActorBase);
    fn debustize_frame(&mut self, frame: FrameId);
    fn frame_is_on(&self, frame: FrameId) -> bool;
    fn set_frame_on(&mut self, frame: FrameId, on: bool);
    fn set_frame_pos(&mut self, frame: FrameId, pos: Vec3);
    fn set_frame_dir(&mut self, frame: FrameId, dir: Vec3, roll: f32);
    fn set_frame_dir1(&mut self, frame: FrameId, dir: Vec3, up: Vec3);
    fn update_frame(&mut self, frame: FrameId);
    fn set_frame_sector(&mut self, frame: FrameId);
    fn tick_frame(&mut self, frame: FrameId, time: u32);
    fn link_frame_to(&mut self, frame: FrameId, parent: Option<FrameId>, flags: u32);
    fn release_frame(&mut self, frame: FrameId);
    fn frame_hr_bbox(&self, frame: FrameId) -> BBox;
    fn frame_world_scale(&self, frame: FrameId) -> Vec3;
    fn frame_rot_matrix(&self, frame: FrameId) -> Mat3;
    fn test_line_v(
        &mut self,
        from: Vec3,
        dir: Vec3,
        flags: u32,
        flags2: u32,
        ignore_coll: Option<&DynCollObject>,
    ) -> Option<LineHitResult>;
    fn dyn_insert(&mut self, coll: &DynCollObject);
    fn dyn_update(&mut self, coll: &DynCollObject);
    fn dyn_erase(&mut self, coll: &DynCollObject);
    fn invalidate_actor(&mut self, actor: ActorId, flag: bool);
    fn remove_temporary_actor(&mut self, actor: ActorId);
}

/// Thrown projectile/bottle physics actor (`C_bottle`, `C_bottle.cpp`).
#[derive(Debug, Clone, PartialEq)]
pub struct BottleActor {
    pub base: ActorBase,
    pub move_dir: Vec3,
    pub speed: f32,
    pub fall_speed: f32,
    pub set_states: bool,
    pub bounce: f32,
    pub hit_normal: Vec3,
    pub rot_axis: Vec3,
    pub radius: f32,
    pub axis: Vec3,
    pub coll: DynCollObject,
    pub use_coll: bool,
    pub bounces: i32,
    pub hit: bool,
    pub start_pos: Vec3,
    pub start_motion: Vec3,
    pub start_fall_speed: f32,
    pub unknown_124: i32,
    pub moving: bool,
    pub hit_material: i32,
    pub hit_actor: Option<ActorId>,
    pub level_only: bool,
}

impl BottleActor {
    pub fn new(id: ActorId) -> Self {
        let mut base = ActorBase::new(id, ACTOR_BOTTLE);
        base.unknown_6d = true;
        Self {
            base,
            move_dir: Vec3::ZERO,
            speed: 0.0,
            fall_speed: 0.0,
            set_states: true,
            bounce: BOTTLE_DEFAULT_BOUNCE,
            hit_normal: Vec3::ZERO,
            rot_axis: Vec3::UNIT_Y,
            radius: 0.0,
            axis: Vec3::UNIT_Y,
            coll: DynCollObject::default(),
            use_coll: true,
            bounces: 0,
            hit: false,
            start_pos: Vec3::ZERO,
            start_motion: Vec3::ZERO,
            start_fall_speed: 0.0,
            unknown_124: 0,
            moving: true,
            hit_material: 0,
            hit_actor: None,
            level_only: false,
        }
    }

    /// `C_bottle::Init` (`C_bottle.cpp:24`).
    pub fn init<H: BottleWorldHost>(&mut self, frame: Option<FrameId>, host: &mut H) -> bool {
        let Some(frm) = frame else {
            return false;
        };
        if !host.actor_init(self.base.id, frm) {
            return false;
        }
        self.base.frame = Some(frm);
        host.debustize_frame(frm);
        true
    }

    /// `C_bottle::AI` (`C_bottle.cpp:47`): thrown ballistic step, reflection bounce, and spin.
    pub fn ai<H: BottleWorldHost>(&mut self, time: u32, host: &mut H) {
        if self.fall_speed > BOTTLE_FALL_SPEED_LIMIT {
            if self.set_states {
                self.base.set_act_state(ACTSTATE_NONE);
            } else {
                self.moving = false;
            }
            return;
        }
        if self.speed <= MRG_ZERO && self.fall_speed <= MRG_ZERO {
            if self.set_states {
                self.base.set_act_state(ACTSTATE_INACTIVE);
            } else {
                self.moving = false;
            }
            return;
        }

        let from = self.base.pos;
        let mut step = Vec3::new(0.0, -self.fall_speed, 0.0);
        if self.speed != 0.0 {
            step += self.move_dir * self.speed;
        }
        let len = step.magnitude();
        let dist = len * (time as f32 / 1000.0);
        step.normalize();
        step *= dist;
        let mut ext = step;
        ext.normalize();
        ext *= self.radius;

        let coll_flags = if self.level_only {
            COLF_ALL
        } else {
            DYNCOLLF_UPPER
        };
        let col = host.test_line_v(from, step + ext, coll_flags, 0, Some(&self.coll));
        self.hit_material = col.map(|c| i32::from(c.material)).unwrap_or(0);
        self.hit = col.is_some();

        if let Some(hit) = col {
            self.hit_actor = if (hit.flags & COLLHF_DYNAMIC) != 0 {
                hit.owner
            } else {
                None
            };
            self.bounces += 1;
            let mut normal = hit.normal;
            self.hit_normal = normal;
            ext *= -1.0;
            let angle = normal.angle_to(ext);
            ext.normalize();
            if angle < PI {
                ext *= self.radius;
            }
            self.base.pos = hit.hit_pos + ext;
            self.fall_speed = 0.0;
            if len < BOTTLE_REST_SPEED_LIMIT
                && f64::from(normal.angle_to(Vec3::UNIT_Y)) < BOTTLE_REST_FLOOR_ANGLE
            {
                self.speed = 0.0;
                self.fall_speed = 0.0;
                self.move_dir.zero();
                self.hit = false;
            } else {
                self.speed = len * self.bounce;
                if step.angle_to(normal) < FRAC_PI_2 {
                    normal *= -1.0;
                }
                step.normalize();
                normal.normalize();
                self.move_dir = normal.cross(step) * 2.0;
                self.move_dir = self.move_dir.cross(normal);
                self.move_dir -= step;
                self.move_dir.normalize();
                self.base.pos += self.move_dir * BOTTLE_IMPULSE_OFFSET;
            }
        } else {
            self.base.pos += step;
            self.fall_speed = (f64::from(self.fall_speed) + f64::from(time as f32) * 0.01) as f32;
        }

        let q = Quat::from_axis_angle(self.rot_axis, len * time as f32 / 2000.0);
        let m = q.rotation_matrix();
        self.base.dir = m.mul_row_vec(self.base.dir);
        self.axis = m.mul_row_vec(self.axis);
    }

    /// `C_bottle::Update` (`C_bottle.cpp:133`).
    pub fn update<H: BottleWorldHost>(&mut self, host: &mut H) {
        if let Some(frame) = self.base.frame {
            host.set_frame_pos(frame, self.base.pos);
            host.set_frame_dir1(frame, self.base.dir, self.axis);
            host.update_frame(frame);
            host.set_frame_sector(frame);
        }
        if self.use_coll {
            self.coll.bsphere.pos = self.base.pos;
            host.dyn_update(&self.coll);
        }
    }

    /// `C_bottle::GameInit` (`C_bottle.cpp:154`).
    pub fn game_init<H: BottleWorldHost, R: RandomSource>(&mut self, host: &mut H, rng: &mut R) {
        host.actor_game_init(&mut self.base);
        self.speed = 0.0;
        self.fall_speed = 0.0;
        self.hit_normal = Vec3::ZERO;
        self.rot_axis = Vec3::new(rng.next_unit(), rng.next_unit(), rng.next_unit());
        self.set_states = true;
        self.bounces = 0;
        self.hit = false;
        self.hit_material = 0;
        self.hit_actor = None;
        self.bounce = BOTTLE_DEFAULT_BOUNCE;
        self.level_only = false;

        if let Some(frame) = self.base.frame {
            let bbox = host.frame_hr_bbox(frame);
            let size = bbox.max - bbox.min;
            let scale = host.frame_world_scale(frame);
            self.radius = scale.mul_component(size).magnitude() * 0.5;
            let rot = host.frame_rot_matrix(frame);
            self.axis = rot.mul_row_vec(Vec3::UNIT_Y);
        }

        if self.use_coll {
            self.coll = DynCollObject {
                coll_type: DYNCOLL_SPHERE,
                frame: self.base.frame,
                flags: DYNCOLLF_BOTTLE,
                bsphere: BSphere {
                    pos: self.base.pos,
                    radius: self.radius,
                },
                owner: Some(self.base.id),
            };
            host.dyn_insert(&self.coll);
        }

        self.start_pos = self.base.pos;
        self.start_motion = self.move_dir * self.speed;
        self.start_fall_speed = self.fall_speed;
        self.unknown_124 = 0;
        self.base.set_act_state(ACTSTATE_INACTIVE);
    }

    /// `C_bottle::GameDone` (`C_bottle.cpp:198`).
    pub fn game_done<H: BottleWorldHost>(&mut self, host: &mut H) {
        if self.use_coll {
            host.dyn_erase(&self.coll);
        }
        host.actor_game_done(&mut self.base);
    }

    /// `C_bottle::SaveGameSave` (`0x00413480`, RVA `0x13480`, `C_bottle.cpp:215`).
    ///
    /// Writes `S_actor_savegame` (`0x0d` bytes) followed by packed `S_bottle_savegame`
    /// (`0x53` bytes, total `0x60` bytes).
    pub fn save_game_save<H: BottleWorldHost>(&self, out: &mut ChunkBuffer, host: &H) -> bool {
        let frame_on = self
            .base
            .frame
            .map(|f| host.frame_is_on(f))
            .unwrap_or(false);
        if !self.base.save_game_save(out, frame_on) {
            return false;
        }
        out.write_u8(BOTTLE_SAVEGAME_VERSION);
        out.write_vec3(self.base.pos);
        out.write_vec3(self.base.dir);
        out.write_vec3(self.move_dir);
        out.write_f32(self.speed);
        out.write_f32(self.fall_speed);
        out.write_bool(self.set_states);
        out.write_vec3(self.hit_normal);
        out.write_f32(self.radius);
        out.write_vec3(self.axis);
        out.write_i32(self.bounces);
        out.write_bool(self.hit);
        out.write_i32(self.hit_material);
        true
    }

    /// `C_bottle::SaveGameLoad` (`0x00413560`, RVA `0x13560`, `C_bottle.cpp:239`).
    ///
    /// Loads `S_actor_savegame` and `S_bottle_savegame` (version 1), then places and
    /// updates the bottle's frame at the restored `pos` and `dir`.
    pub fn save_game_load<H: BottleWorldHost>(
        &mut self,
        input: &mut ChunkBuffer,
        host: &mut H,
    ) -> bool {
        let Some(frame_on) = self.base.save_game_load(input) else {
            return false;
        };
        if let Some(frame) = self.base.frame {
            host.set_frame_on(frame, frame_on);
        }
        if input.remaining() < BOTTLE_SAVEGAME_SIZE {
            return false;
        }
        let Some(version) = input.read_u8() else {
            return false;
        };
        if version != BOTTLE_SAVEGAME_VERSION {
            return false;
        }
        let Some(pos) = input.read_vec3() else {
            return false;
        };
        let Some(dir) = input.read_vec3() else {
            return false;
        };
        let Some(move_dir) = input.read_vec3() else {
            return false;
        };
        let Some(speed) = input.read_f32() else {
            return false;
        };
        let Some(fall_speed) = input.read_f32() else {
            return false;
        };
        let Some(set_states) = input.read_bool() else {
            return false;
        };
        let Some(hit_normal) = input.read_vec3() else {
            return false;
        };
        let Some(radius) = input.read_f32() else {
            return false;
        };
        let Some(axis) = input.read_vec3() else {
            return false;
        };
        let Some(bounces) = input.read_i32() else {
            return false;
        };
        let Some(hit) = input.read_bool() else {
            return false;
        };
        let Some(hit_material) = input.read_i32() else {
            return false;
        };

        self.base.pos = pos;
        self.base.dir = dir;
        self.move_dir = move_dir;
        self.speed = speed;
        self.fall_speed = fall_speed;
        self.set_states = set_states;
        self.hit_normal = hit_normal;
        self.radius = radius;
        self.axis = axis;
        self.bounces = bounces;
        self.hit = hit;
        self.hit_material = hit_material;

        if let Some(frame) = self.base.frame {
            host.set_frame_pos(frame, self.base.pos);
            host.set_frame_dir(frame, self.base.dir, 0.0);
            host.update_frame(frame);
        }
        true
    }

    /// `C_bottle::Collision` (`0x00413840`, RVA `0x13840`, `C_bottle.cpp:277`).
    ///
    /// Reacts only to `ACTOR_PLAYER`, `ACTOR_BOTTLE`, or `ACTOR_ENTITY`: combines `event.v2`
    /// with current velocity `move_dir * speed`, randomizes `rot_axis`, updates `speed` and
    /// normalized `move_dir`, shifts `event.v1` in place by `hit_normal * 0.01` (exact PC
    /// behavior), and wakes the actor to `ACTSTATE_ACTIVE`.
    pub fn collision<R: RandomSource>(&mut self, event: &mut CollisionEvent, rng: &mut R) -> bool {
        match event.other_actor_type {
            ACTOR_PLAYER | ACTOR_BOTTLE | ACTOR_ENTITY => {}
            _ => return false,
        }
        let motion = event.v2 + self.move_dir * self.speed;
        self.rot_axis = Vec3::new(rng.next_unit(), rng.next_unit(), rng.next_unit());
        self.speed = motion.magnitude();
        self.move_dir = motion;
        self.move_dir.normalize();
        event.v1 += self.hit_normal * BOTTLE_IMPULSE_OFFSET;
        self.base.set_act_state(ACTSTATE_ACTIVE);
        true
    }
}

// ============================================================================
// 5. C_smoke_trail (game/actors/C_smoke_trail.cpp — 5 functions)
// ============================================================================

/// Explosion debris smoke-trail actor (`C_smoke_trail`, `C_smoke_trail.cpp`).
#[derive(Debug, Clone, PartialEq)]
pub struct SmokeTrailActor {
    pub bottle: BottleActor,
}

impl SmokeTrailActor {
    pub fn new(id: ActorId) -> Self {
        let mut bottle = BottleActor::new(id);
        bottle.use_coll = false;
        bottle.base.unknown_6d = false;
        bottle.base.actor_type = ACTOR_SMOKE_TRAIL;
        Self { bottle }
    }

    /// `C_smoke_trail::Init` (`0x00430830`, RVA `0x30830`, `C_smoke_trail.cpp:25`).
    pub fn init<H: BottleWorldHost>(&mut self, frame: Option<FrameId>, host: &mut H) -> bool {
        if frame.is_none() {
            return false;
        }
        self.bottle.init(frame, host)
    }

    /// `C_smoke_trail::AI` (`0x004aa310`, RVA `0xaa310`, `C_smoke_trail.cpp:34`).
    ///
    /// Runs `C_bottle::AI` and removes the temporary actor once at rest
    /// (`speed <= MRG_ZERO && fall_speed <= MRG_ZERO`) or falling faster than `50.0`.
    pub fn ai<H: BottleWorldHost>(&mut self, time: u32, host: &mut H) {
        self.bottle.ai(time, host);
        if (self.bottle.speed <= MRG_ZERO && self.bottle.fall_speed <= MRG_ZERO)
            || self.bottle.fall_speed > BOTTLE_FALL_SPEED_LIMIT
        {
            let id = self.bottle.base.id;
            host.invalidate_actor(id, false);
            host.remove_temporary_actor(id);
        }
    }

    /// `C_smoke_trail::Update` (`0x004aa380`, RVA `0xaa380`, `C_smoke_trail.cpp:45`).
    pub fn update<H: BottleWorldHost>(&mut self, time: u32, host: &mut H) {
        self.bottle.update(host);
        if let Some(frame) = self.bottle.base.frame {
            host.tick_frame(frame, time);
        }
    }

    /// `C_smoke_trail::GameInit` (`0x004aa3a0`, RVA `0xaa3a0`, `C_smoke_trail.cpp:60`).
    pub fn game_init<H: BottleWorldHost, R: RandomSource>(&mut self, host: &mut H, rng: &mut R) {
        self.bottle.game_init(host, rng);
        self.bottle.axis = Vec3::UNIT_Y;
        self.bottle.set_states = false;
        self.bottle.radius = SMOKE_TRAIL_RADIUS;
        self.bottle.base.not_saved = true;
    }

    /// `C_smoke_trail::GameDone` (`0x004aa400`, RVA `0xaa400`, `C_smoke_trail.cpp:71`).
    pub fn game_done<H: BottleWorldHost>(&mut self, host: &mut H) {
        self.bottle.game_done(host);
        if let Some(frame) = self.bottle.base.frame {
            host.set_frame_on(frame, false);
            host.link_frame_to(frame, None, 0);
            host.release_frame(frame);
        }
    }
}

// ============================================================================
// 6. C_cartridge (game/actors/C_cartridge.cpp — 2 functions)
// ============================================================================

/// Shared pool of 3 cartridge/shell bounce sounds (`C_cartridge::sounds[3]`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct CartridgeSoundPool {
    pub sounds: [Option<SoundId>; CARTRIDGE_SOUNDS],
}

/// Additional sound & camera queries required by `CartridgeActor::ai`.
pub trait CartridgeHost: BottleWorldHost {
    fn active_camera_world_pos(&self) -> Vec3;
    fn sound_is_playing(&self, sound: SoundId, flag: bool) -> bool;
    fn construct_sound(&mut self, sound: SoundId, sound_id: i32) -> bool;
    fn set_sound_pos(&mut self, sound: SoundId, pos: Vec3);
    fn set_sound_sector(&mut self, sound: SoundId);
    fn update_sound(&mut self, sound: SoundId);
    fn set_sound_on(&mut self, sound: SoundId, on: bool);
}

/// Ejected bullet casing / shotgun shell actor (`C_cartridge`, `C_cartridge.cpp`).
#[derive(Debug, Clone, PartialEq)]
pub struct CartridgeActor {
    pub bottle: BottleActor,
    pub shotgun_shell: bool,
}

impl CartridgeActor {
    pub fn new(id: ActorId) -> Self {
        let mut bottle = BottleActor::new(id);
        bottle.use_coll = false;
        bottle.base.unknown_6d = false;
        bottle.base.actor_type = ACTOR_CARTRIDGE;
        Self {
            bottle,
            shotgun_shell: false,
        }
    }

    /// `C_cartridge::AI` (`0x00430850`, RVA `0x30850`, `C_cartridge.cpp:40`).
    ///
    /// Steps `C_bottle::AI`, checks termination (`speed < 0.01 && fall_speed < 0.01`,
    /// `fall_speed > 50.0`, or `bounces > 15`), plays the material's cartridge or shell
    /// sound in the first free slot within 10 m (`dist^2 < 100.0`) of the active camera,
    /// and removes the temporary actor when done.
    pub fn ai<H: CartridgeHost>(
        &mut self,
        time: u32,
        host: &mut H,
        sound_pool: &CartridgeSoundPool,
        materials: &[MaterialSoundEntry],
    ) {
        self.bottle.ai(time, host);
        let mut done = (self.bottle.speed < CARTRIDGE_DONE_SPEED
            && self.bottle.fall_speed < CARTRIDGE_DONE_SPEED)
            || self.bottle.fall_speed > BOTTLE_FALL_SPEED_LIMIT;
        if self.bottle.bounces > CARTRIDGE_MAX_BOUNCES {
            done = true;
        }
        if self.bottle.hit || done {
            let cam_pos = host.active_camera_world_pos();
            if (cam_pos - self.bottle.base.pos).magnitude2() < CARTRIDGE_SOUND_DIST_SQ {
                for slot in sound_pool.sounds {
                    let Some(snd) = slot else {
                        continue;
                    };
                    if host.sound_is_playing(snd, false) {
                        continue;
                    }
                    let sound_id = usize::try_from(self.bottle.hit_material)
                        .ok()
                        .and_then(|idx| materials.get(idx))
                        .map(|mat| {
                            if self.shotgun_shell {
                                mat.shell_sound
                            } else {
                                mat.cartridge_sound
                            }
                        })
                        .unwrap_or(-1);
                    if host.construct_sound(snd, sound_id) {
                        host.set_sound_pos(snd, self.bottle.base.pos);
                        host.set_sound_sector(snd);
                        host.update_sound(snd);
                        host.set_sound_on(snd, true);
                    }
                    break;
                }
            }
            if done {
                let id = self.bottle.base.id;
                host.invalidate_actor(id, false);
                host.remove_temporary_actor(id);
            }
        }
    }

    /// `C_cartridge::GameInit` (`0x00430a70`, RVA `0x30a70`, `C_cartridge.cpp:90`).
    pub fn game_init<H: BottleWorldHost, R: RandomSource>(&mut self, host: &mut H, rng: &mut R) {
        self.bottle.game_init(host, rng);
        self.bottle.axis = Vec3::UNIT_Y;
        self.bottle.set_states = false;
        self.bottle.radius = CARTRIDGE_RADIUS;
        self.bottle.level_only = true;
        self.bottle.base.not_saved = true;
    }
}

// ============================================================================
// 7. C_drop_in_weapon (game/actors/C_drop_in_weapon.cpp — 2 functions)
// ============================================================================

/// Host environment required by `DropInWeaponActor`.
pub trait DropInWeaponHost {
    fn phthing_update(&mut self, time: u32);
    fn frame_world_pos(&self, frame: FrameId) -> Vec3;
    fn invalidate_actor(&mut self, actor: ActorId, flag: bool);
    fn remove_temporary_actor(&mut self, actor: ActorId);
    fn del_using_object(&mut self, using_object: UsingObjectId);
    fn alloc_and_add_using_object(&mut self, obj: UsingObject) -> UsingObjectId;
    fn box_placement_add(&mut self, frame: FrameId, box_number: i32);
    fn box_placement_recompile(&mut self);
    fn link_frame_to(&mut self, frame: FrameId, parent: Option<FrameId>, flags: u32);
    fn release_frame(&mut self, frame: FrameId);
}

/// Dropped physical weapon or crate actor (`C_drop_in_weapon`, `C_drop_in_weapon.cpp`).
#[derive(Debug, Clone, PartialEq)]
pub struct DropInWeaponActor {
    pub base: ActorBase,
    pub item: GameItem,
    pub using_object: UsingObject,
}

impl DropInWeaponActor {
    pub fn new(id: ActorId, using_object_id: UsingObjectId) -> Self {
        let using_object = UsingObject {
            id: using_object_id,
            ..UsingObject::default()
        };
        Self {
            base: ActorBase::new(id, ACTOR_DROP_IN_WEAPON),
            item: GameItem::default(),
            using_object,
        }
    }

    /// `C_drop_in_weapon::Update` (`0x00443660`, RVA `0x43660`, `C_drop_in_weapon.cpp:32`).
    ///
    /// Runs `C_PhThing::Update` and keeps `using_object.pos` at `frame->GetWorldPos() + (0, 0.4, 0)`.
    pub fn update<H: DropInWeaponHost>(&mut self, time: u32, host: &mut H) {
        host.phthing_update(time);
        if let Some(frame) = self.base.frame {
            let mut pos = host.frame_world_pos(frame);
            pos.y += DROP_IN_WEAPON_USING_Y_OFFSET;
            self.using_object.pos = pos;
        }
    }

    /// `C_drop_in_weapon::ChangeState` (`0x004436c0`, RVA `0x436c0`, `C_drop_in_weapon.cpp:51`).
    ///
    /// - `ACTSTATE_INACTIVE`: invalidates & removes temporary actor, deletes actor's
    ///   embedded using object, then either promotes a weapon (`item.id > GAMEITEM_NONE`)
    ///   to an owned standalone using object (`USINGF_DELETE | USINGF_FRAME`, `radius_sq = 0.5`,
    ///   `pos.y += 0.4`) or returns a crate (`GAMEITEM_NONE`) to `BoxPlacementAdd` +
    ///   `BoxPlacementRecompile`.
    /// - `ACTSTATE_NONE`: deletes embedded using object; if it's a weapon with a frame,
    ///   unlinks, releases, and clears `frame`.
    pub fn change_state<H: DropInWeaponHost>(&mut self, host: &mut H) {
        match self.base.act_state {
            ACTSTATE_INACTIVE => {
                host.invalidate_actor(self.base.id, false);
                host.remove_temporary_actor(self.base.id);
                host.del_using_object(self.using_object.id);
                if self.item.id > GAMEITEM_NONE {
                    let mut pos = self
                        .base
                        .frame
                        .map(|f| host.frame_world_pos(f))
                        .unwrap_or(Vec3::ZERO);
                    pos.y += DROP_IN_WEAPON_USING_Y_OFFSET;
                    let standalone = UsingObject {
                        id: 0,
                        pos,
                        radius_sq: DROP_IN_WEAPON_USING_RADIUS_SQ,
                        has_matrix: false,
                        flags: USINGF_DELETE | USINGF_FRAME,
                        frame: self.base.frame,
                        actor: None,
                        item: self.item,
                    };
                    let _ = host.alloc_and_add_using_object(standalone);
                } else {
                    if let Some(frame) = self.base.frame {
                        host.box_placement_add(frame, self.item.ammo_loaded);
                    }
                    host.box_placement_recompile();
                }
            }
            ACTSTATE_NONE => {
                host.del_using_object(self.using_object.id);
                if self.item.id > GAMEITEM_NONE {
                    let Some(frame) = self.base.frame.take() else {
                        return;
                    };
                    host.link_frame_to(frame, None, 0);
                    host.release_frame(frame);
                }
            }
            _ => {}
        }
    }
}

// ============================================================================
// Unit Tests (covering all 31 VC6-matched functions)
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    fn assert_vec3_near(a: Vec3, b: Vec3, eps: f32) {
        assert!(
            (a.x - b.x).abs() <= eps && (a.y - b.y).abs() <= eps && (a.z - b.z).abs() <= eps,
            "expected {a:?} near {b:?} within {eps}"
        );
    }

    // ------------------------------------------------------------------------
    // Mock Host: DropOut
    // ------------------------------------------------------------------------

    #[derive(Default)]
    struct MockDropOutHost {
        next_frame_id: FrameId,
        world_pos: BTreeMap<FrameId, Vec3>,
        world_rot: BTreeMap<FrameId, Quat>,
        world_scale: BTreeMap<FrameId, Vec3>,
        local_pos: BTreeMap<FrameId, Vec3>,
        local_rot: BTreeMap<FrameId, Quat>,
        phthing_init_result: bool,
        events: Vec<String>,
        cutscene_calls: Vec<(ActorId, usize, usize, usize)>,
        ai_ticks: Vec<u32>,
        update_ticks: Vec<u32>,
        collisions: usize,
        hits: usize,
    }

    impl MockDropOutHost {
        fn new(phthing_init_result: bool) -> Self {
            Self {
                next_frame_id: 100,
                phthing_init_result,
                ..Self::default()
            }
        }
    }

    impl DropOutHost for MockDropOutHost {
        fn create_visual(&mut self, visual_type: u32) -> FrameId {
            let id = self.next_frame_id;
            self.next_frame_id += 1;
            self.events.push(format!("create_visual:{visual_type:#x}:{id}"));
            id
        }

        fn duplicate_frame(&mut self, dst: FrameId, src: FrameId) {
            self.events.push(format!("duplicate:{dst}:{src}"));
        }

        fn set_frame_on(&mut self, frame: FrameId, on: bool) {
            self.events.push(format!("set_on:{frame}:{on}"));
        }

        fn frame_world_pos(&self, frame: FrameId) -> Vec3 {
            self.world_pos.get(&frame).copied().unwrap_or(Vec3::ZERO)
        }

        fn frame_world_rot(&self, frame: FrameId) -> Quat {
            self.world_rot.get(&frame).copied().unwrap_or(Quat::IDENTITY)
        }

        fn frame_world_scale(&self, frame: FrameId) -> Vec3 {
            self.world_scale
                .get(&frame)
                .copied()
                .unwrap_or(Vec3::new(1.0, 1.0, 1.0))
        }

        fn frame_local_pos(&self, frame: FrameId) -> Vec3 {
            self.local_pos.get(&frame).copied().unwrap_or(Vec3::ZERO)
        }

        fn frame_local_rot(&self, frame: FrameId) -> Quat {
            self.local_rot.get(&frame).copied().unwrap_or(Quat::IDENTITY)
        }

        fn set_frame_pos(&mut self, frame: FrameId, pos: Vec3) {
            self.local_pos.insert(frame, pos);
            self.events.push(format!("set_pos:{frame}"));
        }

        fn set_frame_rot(&mut self, frame: FrameId, rot: Quat) {
            self.local_rot.insert(frame, rot);
            self.events.push(format!("set_rot:{frame}"));
        }

        fn set_frame_scale(&mut self, frame: FrameId, scale: Vec3) {
            self.world_scale.insert(frame, scale);
            self.events.push(format!("set_scale:{frame}"));
        }

        fn set_frame_sector(&mut self, frame: FrameId) {
            self.events.push(format!("set_sector:{frame}"));
        }

        fn update_frame(&mut self, frame: FrameId) {
            self.events.push(format!("update:{frame}"));
        }

        fn link_frame_to(&mut self, frame: FrameId, parent: Option<FrameId>, flags: u32) {
            self.events.push(format!("link:{frame}:{parent:?}:{flags}"));
        }

        fn release_frame(&mut self, frame: FrameId) {
            self.events.push(format!("release:{frame}"));
        }

        fn phthing_init(&mut self, frame: FrameId) -> bool {
            self.events.push(format!("phthing_init:{frame}"));
            self.phthing_init_result
        }

        fn phthing_ai(&mut self, time: u32) {
            self.ai_ticks.push(time);
        }

        fn phthing_update(&mut self, time: u32) {
            self.update_ticks.push(time);
        }

        fn phthing_collision(&mut self, _event: &CollisionEvent) -> bool {
            self.collisions += 1;
            false
        }

        fn phthing_hit(&mut self, _event: &HitEvent) -> bool {
            self.hits += 1;
            false
        }

        fn cutscene_add_actor(&mut self, actor: ActorId, size1: usize, size2: usize, size3: usize) {
            self.cutscene_calls.push((actor, size1, size2, size3));
        }
    }

    #[test]
    fn dropout_init_success_and_failure_cleanup() {
        let mut host = MockDropOutHost::new(true);
        host.world_pos.insert(7, Vec3::new(10.0, 2.0, -3.0));
        host.world_rot.insert(7, Quat::new(0.5, 0.5, 0.5, 0.5));
        host.world_scale.insert(7, Vec3::new(1.5, 1.5, 1.5));

        let mut actor = DropOutActor::new(1);
        assert!(actor.init(7, &mut host));
        assert_eq!(actor.base.frame, Some(100));
        assert_eq!(host.frame_local_pos(100), Vec3::new(10.0, 2.0, -3.0));
        assert_eq!(host.frame_local_rot(100), Quat::new(0.5, 0.5, 0.5, 0.5));
        assert_eq!(
            host.events,
            vec![
                format!("create_visual:{I3D_VISUAL_OBJECT:#x}:100"),
                "duplicate:100:7".to_string(),
                "set_on:100:true".to_string(),
                "set_pos:100".to_string(),
                "set_rot:100".to_string(),
                "set_scale:100".to_string(),
                "set_sector:100".to_string(),
                "update:100".to_string(),
                "phthing_init:100".to_string(),
            ]
        );

        let mut fail_host = MockDropOutHost::new(false);
        let mut fail_actor = DropOutActor::new(2);
        assert!(!fail_actor.init(7, &mut fail_host));
        assert!(fail_host.events.iter().any(|e| e == "link:100:None:0"));
        assert!(fail_host.events.iter().any(|e| e == "release:100"));
    }

    #[test]
    fn dropout_ai_update_collision_hit_and_fading_transitions() {
        let mut host = MockDropOutHost::new(true);
        let mut actor = DropOutActor::new(5);
        let coll_ev = CollisionEvent::default();
        let hit_ev = HitEvent::default();

        actor.ai(16, &mut host);
        actor.update(16, &mut host);
        assert!(actor.collision(&coll_ev, &mut host));
        assert!(actor.hit(&hit_ev, &mut host));
        assert_eq!(host.ai_ticks, vec![16]);
        assert_eq!(host.update_ticks, vec![16]);
        assert_eq!(host.collisions, 1);
        assert_eq!(host.hits, 1);
        assert_eq!(actor.base.act_state, ACTSTATE_ACTIVE);

        // When fading, each callback skips C_PhThing and moves to ACTSTATE_NONE.
        for mode in 0..4 {
            let mut fading_actor = DropOutActor::new(10 + mode);
            fading_actor.fading = true;
            match mode {
                0 => fading_actor.ai(20, &mut host),
                1 => fading_actor.update(20, &mut host),
                2 => assert!(fading_actor.collision(&coll_ev, &mut host)),
                _ => assert!(fading_actor.hit(&hit_ev, &mut host)),
            }
            assert_eq!(fading_actor.base.act_state, ACTSTATE_NONE);
            assert!(fading_actor.base.act_state_changed);
        }
        assert_eq!(host.ai_ticks.len(), 1);
        assert_eq!(host.update_ticks.len(), 1);
        assert_eq!(host.collisions, 1);
        assert_eq!(host.hits, 1);
    }

    #[test]
    fn dropout_add_to_cutscene_and_record_key() {
        let mut host = MockDropOutHost::new(true);
        let mut actor = DropOutActor::new(42);
        actor.base.frame = Some(55);
        assert!(actor.add_to_cutscene(&mut host));
        assert_eq!(
            host.cutscene_calls,
            vec![(42, DROPOUT_RECORD_SIZE, DROPOUT_RECORD_SIZE, DROPOUT_RECORD_SIZE)]
        );

        // First key records unconditionally even if inactive.
        actor.base.act_state = ACTSTATE_INACTIVE;
        host.local_pos.insert(55, Vec3::new(1.0, 2.0, 3.0));
        host.local_rot.insert(55, Quat::new(1.0, 0.0, 0.0, 0.0));
        assert_eq!(actor.record_key(1000, &host), DROPOUT_REC_TYPE);
        assert_eq!(actor.records.entries.len(), 1);

        // While inactive and < 200 ms elapsed, skips recording.
        host.local_pos.insert(55, Vec3::new(9.0, 9.0, 9.0));
        assert_eq!(actor.record_key(1199, &host), -1);
        assert_eq!(actor.records.entries.len(), 1);

        // At >= 200 ms while inactive, records but locks pose to the previous record!
        assert_eq!(actor.record_key(1200, &host), DROPOUT_REC_TYPE);
        assert_eq!(actor.records.entries.len(), 2);
        assert_eq!(actor.records.entries[1].pos, Vec3::new(1.0, 2.0, 3.0));
        assert_eq!(actor.records.entries[1].time, 1200);

        // When active again, records immediately with live frame pose.
        actor.base.act_state = ACTSTATE_ACTIVE;
        host.local_pos.insert(55, Vec3::new(4.0, 5.0, 6.0));
        assert_eq!(actor.record_key(1210, &host), DROPOUT_REC_TYPE);
        assert_eq!(actor.records.entries.len(), 3);
        assert_eq!(actor.records.entries[2].pos, Vec3::new(4.0, 5.0, 6.0));
    }

    // ------------------------------------------------------------------------
    // Mock Host: Scatter
    // ------------------------------------------------------------------------

    #[derive(Default)]
    struct MockScatterHost {
        next_frame: FrameId,
        types: BTreeMap<FrameId, u32>,
        children: BTreeMap<FrameId, Vec<FrameId>>,
        world_pos: BTreeMap<FrameId, Vec3>,
        local_pos: BTreeMap<FrameId, Vec3>,
        dir1_calls: Vec<(FrameId, Vec3, Vec3)>,
        ref_increments: Vec<FrameId>,
        releases: Vec<FrameId>,
        debustized: Vec<FrameId>,
        inserted_colls: Vec<DynCollObject>,
        erased_colls: Vec<DynCollObject>,
        ground_y: Option<f32>,
        duplicated_from: Vec<(ActorId, ActorId)>,
        actor_game_inited: bool,
        actor_game_done_called: bool,
    }

    impl MockScatterHost {
        fn new() -> Self {
            Self {
                next_frame: 500,
                ..Self::default()
            }
        }
    }

    impl ScatterHost for MockScatterHost {
        fn frame_type(&self, frame: FrameId) -> u32 {
            self.types.get(&frame).copied().unwrap_or(0)
        }

        fn actor_init(&mut self, _actor: ActorId, _frame: FrameId) -> bool {
            true
        }

        fn actor_duplicate_from(&mut self, dst: ActorId, src: ActorId) {
            self.duplicated_from.push((dst, src));
        }

        fn actor_game_init(&mut self, base: &mut ActorBase) {
            self.actor_game_inited = true;
            base.alive = true;
        }

        fn actor_game_done(&mut self, _base: &mut ActorBase) {
            self.actor_game_done_called = true;
        }

        fn frame_num_children(&self, frame: FrameId) -> usize {
            self.children.get(&frame).map(Vec::len).unwrap_or(0)
        }

        fn frame_get_child(&self, frame: FrameId, index: usize) -> Option<FrameId> {
            self.children.get(&frame).and_then(|v| v.get(index).copied())
        }

        fn frame_add_ref(&mut self, frame: FrameId) {
            self.ref_increments.push(frame);
        }

        fn create_visual(&mut self, _visual_type: u32) -> FrameId {
            let id = self.next_frame;
            self.next_frame += 1;
            self.types.insert(id, FRAME_VISUAL);
            id
        }

        fn duplicate_frame(&mut self, _dst: FrameId, _src: FrameId) {}

        fn link_frame_to(&mut self, _frame: FrameId, _parent: Option<FrameId>, _flags: u32) {}

        fn frame_world_pos(&self, frame: FrameId) -> Vec3 {
            self.world_pos.get(&frame).copied().unwrap_or(Vec3::ZERO)
        }

        fn set_frame_pos(&mut self, frame: FrameId, pos: Vec3) {
            self.local_pos.insert(frame, pos);
            let parent_pos = self.world_pos.get(&10).copied().unwrap_or(Vec3::ZERO);
            self.world_pos.insert(frame, parent_pos + pos);
        }

        fn set_frame_dir(&mut self, _frame: FrameId, _dir: Vec3, _roll: f32) {}

        fn set_frame_dir1(&mut self, frame: FrameId, dir: Vec3, up: Vec3) {
            self.dir1_calls.push((frame, dir, up));
        }

        fn update_frame(&mut self, _frame: FrameId) {}

        fn release_frame(&mut self, frame: FrameId) {
            self.releases.push(frame);
        }

        fn debustize_frame(&mut self, frame: FrameId) {
            self.debustized.push(frame);
        }

        fn test_line_v(
            &mut self,
            from: Vec3,
            _dir: Vec3,
            _flags: u32,
            _flags2: u32,
        ) -> Option<LineHitResult> {
            self.ground_y.map(|gy| LineHitResult {
                hit_pos: Vec3::new(from.x, gy, from.z),
                normal: Vec3::UNIT_Y,
                ..LineHitResult::default()
            })
        }

        fn dyn_insert(&mut self, coll: &DynCollObject) {
            self.inserted_colls.push(*coll);
        }

        fn dyn_erase(&mut self, coll: &DynCollObject) {
            self.erased_colls.push(*coll);
        }
    }

    #[test]
    fn scatter_init_save_load_and_duplicate() {
        let mut host = MockScatterHost::new();
        host.types.insert(10, FRAME_MODEL);
        host.types.insert(11, FRAME_VISUAL);

        let mut actor = ScatterActor::new(1);
        assert!(!actor.init(None, &mut host));
        assert!(!actor.init(Some(11), &mut host));
        assert!(actor.init(Some(10), &mut host));
        assert_eq!(actor.base.frame, Some(10));

        actor.radius = 7.5;
        actor.counts = [3, 0, 2, 1, 0, 0, 4];

        let mut chunk = ChunkBuffer::new();
        assert!(actor.save_data(&mut chunk));
        assert_eq!(chunk.as_bytes().len(), SCATTER_DATA_SIZE);

        let mut loaded = ScatterActor::new(2);
        assert!(loaded.load_data(&mut chunk));
        assert_eq!(loaded.radius.to_bits(), 7.5_f32.to_bits());
        assert_eq!(loaded.counts, [3, 0, 2, 1, 0, 0, 4]);

        // Truncated chunk safely rejected.
        let mut short = ChunkBuffer::from_bytes(vec![0u8; 10]);
        assert!(!loaded.load_data(&mut short));

        // DuplicateFrom copies radius and counts.
        let mut dup = ScatterActor::new(3);
        dup.duplicate_from(&actor, &mut host);
        assert_eq!(dup.radius.to_bits(), 7.5_f32.to_bits());
        assert_eq!(dup.counts, actor.counts);
        assert_eq!(host.duplicated_from, vec![(3, 1)]);
    }

    #[test]
    fn scatter_game_init_ai_and_game_done() {
        let mut host = MockScatterHost::new();
        host.types.insert(10, FRAME_MODEL);
        host.types.insert(20, FRAME_VISUAL);
        host.types.insert(21, FRAME_SOUND); // non-visual child must be skipped
        host.children.insert(10, vec![20, 21]);
        host.world_pos.insert(10, Vec3::new(100.0, 5.0, 200.0));
        host.ground_y = Some(4.25);

        let mut actor = ScatterActor::new(9);
        assert!(actor.init(Some(10), &mut host));
        actor.radius = 5.0;
        actor.counts = [3, 2, 0, 0, 0, 0, 0];

        let mut rng = MsvcrtRng::new(12345);
        actor.game_init(&mut host, &mut rng);

        assert!(host.actor_game_inited);
        assert!(actor.base.not_saved);
        assert_eq!(actor.objects.len(), 3); // 1 original + 2 cloned; child 1 skipped
        assert_eq!(host.ref_increments, vec![20]);
        assert_eq!(host.debustized.len(), 3);
        assert_eq!(host.inserted_colls.len(), 3);

        for obj in &actor.objects {
            assert_eq!(obj.coll.coll_type, DYNCOLL_SCATTER);
            assert_eq!(obj.coll.owner, Some(9));
            assert!((obj.coll.bsphere.radius - SCATTER_COLL_RADIUS).abs() < 1e-6);
            assert!((obj.coll.bsphere.pos.y - (4.25 + SCATTER_COLL_Y_OFFSET)).abs() < 1e-5);
            assert!((SCATTER_STIFFNESS_BASE..=SCATTER_STIFFNESS_BASE + SCATTER_STIFFNESS_RANGE)
                .contains(&obj.stiffness));
            let lp = host.local_pos.get(&obj.frame).copied().unwrap_or(Vec3::ZERO);
            assert!((lp.y - (4.25 - 5.0)).abs() < 1e-5);
            assert!((lp.x * lp.x + lp.z * lp.z).sqrt() <= 5.0 + 1e-4);
        }

        // Push object 0 and step AI.
        actor.objects[0].force = Vec3::new(4.0, 0.0, 0.0);
        actor.objects[0].stiffness = 1.0;
        actor.ai(100, &mut host); // dt = 0.1, dt^2 = 0.01 -> dir.x = 0.04, dir.y = 1.0
        assert!((actor.objects[0].dir.x - 0.04).abs() < 1e-5);
        assert!((actor.objects[0].dir.y - 1.0).abs() < 1e-6);
        assert!((actor.objects[0].force.x - (-0.04 * 20.0)).abs() < 1e-4);
        assert_eq!(host.dir1_calls.len(), 3);

        // Verify exact right = (up x (0,0,1)) x up orientation.
        let (_, right, up) = host.dir1_calls[0];
        let expected_fwd = up.cross(Vec3::UNIT_Z);
        let expected_right = expected_fwd.cross(up);
        assert_vec3_near(right, expected_right, 1e-6);

        // GameDone erases collisions, releases frames, clears objects.
        actor.game_done(&mut host);
        assert!(host.actor_game_done_called);
        assert_eq!(host.erased_colls.len(), 3);
        assert_eq!(host.releases.len(), 3);
        assert!(actor.objects.is_empty());
    }

    // ------------------------------------------------------------------------
    // Mock Host: BoxNew
    // ------------------------------------------------------------------------

    #[derive(Default)]
    struct MockBoxNewHost {
        game_done_calls: usize,
        dup_calls: Vec<(ActorId, ActorId)>,
        coll_ret: bool,
        hit_ret: bool,
        coll_calls: usize,
        hit_calls: usize,
    }

    impl BoxNewHost for MockBoxNewHost {
        fn phthing_game_done(&mut self, _base: &mut ActorBase) {
            self.game_done_calls += 1;
        }

        fn phthing_duplicate_from(&mut self, dst: ActorId, src: ActorId) {
            self.dup_calls.push((dst, src));
        }

        fn phthing_collision(&mut self, _event: &CollisionEvent) -> bool {
            self.coll_calls += 1;
            self.coll_ret
        }

        fn phthing_hit(&mut self, _event: &HitEvent) -> bool {
            self.hit_calls += 1;
            self.hit_ret
        }
    }

    #[test]
    fn box_new_save_duplicate_collision_hit_and_game_done() {
        let mut host = MockBoxNewHost {
            coll_ret: true,
            hit_ret: false,
            ..MockBoxNewHost::default()
        };

        let mut src = BoxNewActor::new(10);
        src.is_box = false;
        src.radius = 0.45;
        src.width = 0.22;
        src.weight = 35.0;
        src.friction = 0.8;
        src.rolling_friction = 0.03;
        src.hit_sound = 7;
        src.hit_sound_restart = false;
        src.material = 13;

        let mut chunk = ChunkBuffer::new();
        assert!(src.save_data(&mut chunk));
        assert_eq!(chunk.as_bytes().len(), BOX_NEW_DATA_SIZE);
        assert_eq!(chunk.read_u8(), Some(BOX_NEW_DATA_VERSION));
        assert_eq!(chunk.read_bool(), Some(false));
        assert_eq!(chunk.read_f32().map(f32::to_bits), Some(0.45_f32.to_bits()));
        assert_eq!(chunk.read_f32().map(f32::to_bits), Some(0.22_f32.to_bits()));
        assert_eq!(chunk.read_f32().map(f32::to_bits), Some(35.0_f32.to_bits()));
        assert_eq!(chunk.read_f32().map(f32::to_bits), Some(0.8_f32.to_bits()));
        assert_eq!(chunk.read_f32().map(f32::to_bits), Some(0.03_f32.to_bits()));
        assert_eq!(chunk.read_i32(), Some(7));
        assert_eq!(chunk.read_bool(), Some(false));
        assert_eq!(chunk.read_i32(), Some(13));
        assert_eq!(chunk.remaining(), 0);

        let mut dst = BoxNewActor::new(11);
        dst.duplicate_from(&src, &mut host);
        assert_eq!(host.dup_calls, vec![(11, 10)]);
        assert!(!dst.is_box);
        assert_eq!(dst.weight.to_bits(), 35.0_f32.to_bits());
        assert_eq!(dst.rolling_friction.to_bits(), 0.03_f32.to_bits());
        // DuplicateFrom intentionally does not copy hit_sound/material (exact VC6 parity).
        assert_eq!(dst.hit_sound, -1);
        assert_eq!(dst.material, -1);

        assert!(!dst.hit);
        assert!(dst.collision(&CollisionEvent::default(), &mut host));
        assert!(dst.hit);
        dst.hit = false;
        assert!(!dst.hit(&HitEvent::default(), &mut host));
        assert!(dst.hit);
        assert_eq!(host.coll_calls, 1);
        assert_eq!(host.hit_calls, 1);

        dst.game_done(&mut host);
        assert_eq!(host.game_done_calls, 1);
    }

    // ------------------------------------------------------------------------
    // Mock Host: Bottle / SmokeTrail / Cartridge
    // ------------------------------------------------------------------------

    #[derive(Default)]
    struct MockBottleHost {
        frame_on: BTreeMap<FrameId, bool>,
        frame_pos: BTreeMap<FrameId, Vec3>,
        frame_dir: BTreeMap<FrameId, Vec3>,
        frame_ticks: Vec<(FrameId, u32)>,
        unlinked: Vec<FrameId>,
        released: Vec<FrameId>,
        debustized: Vec<FrameId>,
        invalidated: Vec<(ActorId, bool)>,
        removed_temp: Vec<ActorId>,
        dyn_inserted: usize,
        dyn_updated: usize,
        dyn_erased: usize,
        next_line_hit: Option<LineHitResult>,
        last_line_flags: Option<u32>,
        camera_pos: Vec3,
        sound_playing: BTreeMap<SoundId, bool>,
        construct_sound_ok: bool,
        played_sounds: Vec<(SoundId, i32, Vec3)>,
        construct_attempts: Vec<(SoundId, i32)>,
    }

    impl BottleWorldHost for MockBottleHost {
        fn actor_init(&mut self, _actor: ActorId, _frame: FrameId) -> bool {
            true
        }

        fn actor_game_init(&mut self, base: &mut ActorBase) {
            base.alive = true;
            base.dead = false;
        }

        fn actor_game_done(&mut self, _base: &mut ActorBase) {}

        fn debustize_frame(&mut self, frame: FrameId) {
            self.debustized.push(frame);
        }

        fn frame_is_on(&self, frame: FrameId) -> bool {
            self.frame_on.get(&frame).copied().unwrap_or(true)
        }

        fn set_frame_on(&mut self, frame: FrameId, on: bool) {
            self.frame_on.insert(frame, on);
        }

        fn set_frame_pos(&mut self, frame: FrameId, pos: Vec3) {
            self.frame_pos.insert(frame, pos);
        }

        fn set_frame_dir(&mut self, frame: FrameId, dir: Vec3, _roll: f32) {
            self.frame_dir.insert(frame, dir);
        }

        fn set_frame_dir1(&mut self, frame: FrameId, dir: Vec3, _up: Vec3) {
            self.frame_dir.insert(frame, dir);
        }

        fn update_frame(&mut self, _frame: FrameId) {}
        fn set_frame_sector(&mut self, _frame: FrameId) {}

        fn tick_frame(&mut self, frame: FrameId, time: u32) {
            self.frame_ticks.push((frame, time));
        }

        fn link_frame_to(&mut self, frame: FrameId, _parent: Option<FrameId>, _flags: u32) {
            self.unlinked.push(frame);
        }

        fn release_frame(&mut self, frame: FrameId) {
            self.released.push(frame);
        }

        fn frame_hr_bbox(&self, _frame: FrameId) -> BBox {
            BBox {
                min: Vec3::new(-0.2, -0.2, -0.2),
                max: Vec3::new(0.2, 0.2, 0.2),
            }
        }

        fn frame_world_scale(&self, _frame: FrameId) -> Vec3 {
            Vec3::new(1.0, 1.0, 1.0)
        }

        fn frame_rot_matrix(&self, _frame: FrameId) -> Mat3 {
            Mat3::IDENTITY
        }

        fn test_line_v(
            &mut self,
            _from: Vec3,
            _dir: Vec3,
            flags: u32,
            _flags2: u32,
            _ignore_coll: Option<&DynCollObject>,
        ) -> Option<LineHitResult> {
            self.last_line_flags = Some(flags);
            self.next_line_hit
        }

        fn dyn_insert(&mut self, _coll: &DynCollObject) {
            self.dyn_inserted += 1;
        }

        fn dyn_update(&mut self, _coll: &DynCollObject) {
            self.dyn_updated += 1;
        }

        fn dyn_erase(&mut self, _coll: &DynCollObject) {
            self.dyn_erased += 1;
        }

        fn invalidate_actor(&mut self, actor: ActorId, flag: bool) {
            self.invalidated.push((actor, flag));
        }

        fn remove_temporary_actor(&mut self, actor: ActorId) {
            self.removed_temp.push(actor);
        }
    }

    impl CartridgeHost for MockBottleHost {
        fn active_camera_world_pos(&self) -> Vec3 {
            self.camera_pos
        }

        fn sound_is_playing(&self, sound: SoundId, _flag: bool) -> bool {
            self.sound_playing.get(&sound).copied().unwrap_or(false)
        }

        fn construct_sound(&mut self, sound: SoundId, sound_id: i32) -> bool {
            self.construct_attempts.push((sound, sound_id));
            self.construct_sound_ok
        }

        fn set_sound_pos(&mut self, sound: SoundId, pos: Vec3) {
            let sid = self
                .construct_attempts
                .last()
                .map(|&(_, s)| s)
                .unwrap_or(-1);
            self.played_sounds.push((sound, sid, pos));
        }

        fn set_sound_sector(&mut self, _sound: SoundId) {}
        fn update_sound(&mut self, _sound: SoundId) {}

        fn set_sound_on(&mut self, sound: SoundId, on: bool) {
            self.sound_playing.insert(sound, on);
        }
    }

    #[test]
    fn bottle_savegame_round_trip_and_version_check() {
        let mut host = MockBottleHost::default();
        host.frame_on.insert(30, true);

        let mut bottle = BottleActor::new(77);
        bottle.base.frame = Some(30);
        bottle.base.number = 9001;
        bottle.base.alive = true;
        bottle.base.dead = false;
        bottle.base.act_state = ACTSTATE_INACTIVE;
        bottle.base.pos = Vec3::new(1.5, 2.5, 3.5);
        bottle.base.dir = Vec3::new(0.0, 0.0, -1.0);
        bottle.move_dir = Vec3::new(1.0, 0.0, 0.0);
        bottle.speed = 12.25;
        bottle.fall_speed = 3.75;
        bottle.set_states = false;
        bottle.hit_normal = Vec3::new(0.0, 1.0, 0.0);
        bottle.radius = 0.35;
        bottle.axis = Vec3::new(0.0, 1.0, 0.0);
        bottle.bounces = 4;
        bottle.hit = true;
        bottle.hit_material = 19;

        let mut buf = ChunkBuffer::new();
        assert!(bottle.save_game_save(&mut buf, &host));
        assert_eq!(buf.as_bytes().len(), BOTTLE_TOTAL_SAVEGAME_SIZE);

        let mut restored = BottleActor::new(78);
        restored.base.frame = Some(31);
        assert!(restored.save_game_load(&mut buf, &mut host));
        assert_eq!(buf.remaining(), 0);
        assert_eq!(restored.base.number, 9001);
        assert_eq!(restored.base.act_state, ACTSTATE_INACTIVE);
        assert_eq!(restored.base.pos, bottle.base.pos);
        assert_eq!(restored.base.dir, bottle.base.dir);
        assert_eq!(restored.move_dir, bottle.move_dir);
        assert_eq!(restored.speed.to_bits(), bottle.speed.to_bits());
        assert_eq!(restored.fall_speed.to_bits(), bottle.fall_speed.to_bits());
        assert_eq!(restored.set_states, bottle.set_states);
        assert_eq!(restored.hit_normal, bottle.hit_normal);
        assert_eq!(restored.radius.to_bits(), bottle.radius.to_bits());
        assert_eq!(restored.axis, bottle.axis);
        assert_eq!(restored.bounces, 4);
        assert!(restored.hit);
        assert_eq!(restored.hit_material, 19);
        assert_eq!(host.frame_pos.get(&31), Some(&bottle.base.pos));
        assert_eq!(host.frame_dir.get(&31), Some(&bottle.base.dir));

        // Bad bottle save version must fail cleanly.
        let mut bad_bytes = buf.as_bytes().to_vec();
        bad_bytes[ACTOR_SAVEGAME_SIZE] = 99;
        let mut bad_buf = ChunkBuffer::from_bytes(bad_bytes);
        assert!(!restored.save_game_load(&mut bad_buf, &mut host));
    }

    #[test]
    fn bottle_collision_filters_actor_type_and_mutates_v1_in_place() {
        let mut rng = MsvcrtRng::new(7);
        let mut bottle = BottleActor::new(1);
        bottle.base.act_state = ACTSTATE_INACTIVE;
        bottle.move_dir = Vec3::new(1.0, 0.0, 0.0);
        bottle.speed = 3.0;
        bottle.hit_normal = Vec3::new(0.0, 1.0, 0.0);

        // Non-matching actor type (e.g. ACTOR_CAR) returns false and makes no changes.
        let mut car_ev = CollisionEvent {
            other_actor: 2,
            other_actor_type: ACTOR_CAR,
            v1: Vec3::new(1.0, 2.0, 3.0),
            v2: Vec3::new(0.0, 4.0, 0.0),
            ..CollisionEvent::default()
        };
        assert!(!bottle.collision(&mut car_ev, &mut rng));
        assert_eq!(bottle.base.act_state, ACTSTATE_INACTIVE);
        assert_eq!(car_ev.v1, Vec3::new(1.0, 2.0, 3.0));

        // Player, bottle, and entity collisions succeed and shift v1 by hit_normal * 0.01.
        let mut player_ev = CollisionEvent {
            other_actor: 3,
            other_actor_type: ACTOR_PLAYER,
            v1: Vec3::new(1.0, 2.0, 3.0),
            v2: Vec3::new(0.0, 4.0, 0.0),
            ..CollisionEvent::default()
        };
        assert!(bottle.collision(&mut player_ev, &mut rng));
        assert!((bottle.speed - 5.0).abs() < 1e-5);
        assert_vec3_near(bottle.move_dir, Vec3::new(0.6, 0.8, 0.0), 1e-5);
        assert_vec3_near(player_ev.v1, Vec3::new(1.0, 2.01, 3.0), 1e-6);
        assert_eq!(bottle.base.act_state, ACTSTATE_ACTIVE);
    }

    #[test]
    fn smoke_trail_lifecycle_ai_update_and_teardown() {
        let mut host = MockBottleHost::default();
        let mut rng = MsvcrtRng::new(99);
        let mut trail = SmokeTrailActor::new(200);

        assert!(!trail.init(None, &mut host));
        assert!(trail.init(Some(44), &mut host));
        assert_eq!(host.debustized, vec![44]);

        trail.game_init(&mut host, &mut rng);
        assert_eq!(trail.bottle.axis, Vec3::UNIT_Y);
        assert!(!trail.bottle.set_states);
        assert_eq!(trail.bottle.radius.to_bits(), SMOKE_TRAIL_RADIUS.to_bits());
        assert!(trail.bottle.base.not_saved);
        assert_eq!(host.dyn_inserted, 0); // use_coll is false

        // Moving trail does not self-remove; Update ticks its frame.
        trail.bottle.speed = 5.0;
        trail.bottle.move_dir = Vec3::UNIT_X;
        trail.ai(100, &mut host);
        assert!(host.removed_temp.is_empty());
        trail.update(100, &mut host);
        assert_eq!(host.frame_ticks, vec![(44, 100)]);

        // At rest (or fall_speed > 50.0), AI invalidates & removes temporary actor.
        trail.bottle.speed = 0.0;
        trail.bottle.fall_speed = 0.0;
        trail.ai(16, &mut host);
        assert_eq!(host.invalidated, vec![(200, false)]);
        assert_eq!(host.removed_temp, vec![200]);

        // Fast-fall removal path.
        let mut fast_trail = SmokeTrailActor::new(201);
        assert!(fast_trail.init(Some(45), &mut host));
        fast_trail.game_init(&mut host, &mut rng);
        fast_trail.bottle.speed = 1.0;
        fast_trail.bottle.fall_speed = 51.0;
        fast_trail.ai(16, &mut host);
        assert_eq!(host.removed_temp, vec![200, 201]);

        // GameDone turns frame off, unlinks, and releases.
        trail.game_done(&mut host);
        assert_eq!(host.frame_on.get(&44), Some(&false));
        assert_eq!(host.unlinked, vec![44]);
        assert_eq!(host.released, vec![44]);
        assert_eq!(host.dyn_updated, 0);
        assert_eq!(host.dyn_erased, 0);
    }

    #[test]
    fn cartridge_game_init_and_ai_sound_and_bounce_limit() {
        let mut host = MockBottleHost {
            camera_pos: Vec3::new(0.0, 0.0, 0.0),
            construct_sound_ok: true,
            ..MockBottleHost::default()
        };
        host.sound_playing.insert(1, true); // slot 0 busy
        host.sound_playing.insert(2, false); // slot 1 free
        host.sound_playing.insert(3, false); // slot 2 free

        let pool = CartridgeSoundPool {
            sounds: [Some(1), Some(2), Some(3)],
        };
        let materials = [
            MaterialSoundEntry {
                cartridge_sound: 101,
                shell_sound: 201,
            },
            MaterialSoundEntry {
                cartridge_sound: 102,
                shell_sound: 202,
            },
        ];

        let mut rng = MsvcrtRng::new(55);
        let mut shell = CartridgeActor::new(300);
        shell.bottle.base.frame = Some(60);
        shell.shotgun_shell = true;
        shell.game_init(&mut host, &mut rng);

        assert_eq!(shell.bottle.axis, Vec3::UNIT_Y);
        assert!(!shell.bottle.set_states);
        assert_eq!(shell.bottle.radius.to_bits(), CARTRIDGE_RADIUS.to_bits());
        assert!(shell.bottle.level_only);
        assert!(shell.bottle.base.not_saved);

        // Simulate a bounce hit on material 1 within 10 m of camera.
        shell.bottle.base.pos = Vec3::new(2.0, 1.0, 0.0);
        shell.bottle.speed = 6.0;
        shell.bottle.move_dir = Vec3::new(0.0, -1.0, 0.0);
        host.next_line_hit = Some(LineHitResult {
            hit_pos: Vec3::new(2.0, 0.0, 0.0),
            normal: Vec3::UNIT_Y,
            flags: 0,
            material: 1,
            owner: None,
        });
        shell.ai(50, &mut host, &pool, &materials);
        assert_eq!(host.last_line_flags, Some(COLF_ALL)); // level_only = true
        assert_eq!(host.played_sounds.len(), 1);
        assert_eq!(host.played_sounds[0].0, 2); // first free slot
        assert_eq!(host.played_sounds[0].1, 202); // shotgun shell sound for material 1
        assert!(host.removed_temp.is_empty());

        // Exceeding 15 bounces triggers done & removal.
        shell.bottle.bounces = 15; // next hit makes 16 > 15
        host.sound_playing.insert(2, false);
        shell.ai(50, &mut host, &pool, &materials);
        assert_eq!(host.invalidated, vec![(300, false)]);
        assert_eq!(host.removed_temp, vec![300]);

        // Out of camera range (>= 10 m away) plays no sound even when done.
        let mut far_case = CartridgeActor::new(301);
        far_case.bottle.base.pos = Vec3::new(10.0, 0.0, 0.0); // dist^2 == 100.0 (not < 100.0)
        far_case.bottle.bounces = CARTRIDGE_MAX_BOUNCES + 1;
        host.next_line_hit = None;
        let before = host.played_sounds.len();
        far_case.ai(16, &mut host, &pool, &materials);
        assert_eq!(host.played_sounds.len(), before);
        assert_eq!(host.removed_temp, vec![300, 301]);
    }

    // ------------------------------------------------------------------------
    // Mock Host: DropInWeapon
    // ------------------------------------------------------------------------

    #[derive(Default)]
    struct MockDropInWeaponHost {
        next_using_id: UsingObjectId,
        world_pos: BTreeMap<FrameId, Vec3>,
        phthing_updates: Vec<u32>,
        invalidated: Vec<(ActorId, bool)>,
        removed_temp: Vec<ActorId>,
        deleted_using: Vec<UsingObjectId>,
        added_using: Vec<UsingObject>,
        box_placements: Vec<(FrameId, i32)>,
        box_recompiled: usize,
        unlinked: Vec<FrameId>,
        released: Vec<FrameId>,
    }

    impl MockDropInWeaponHost {
        fn new() -> Self {
            Self {
                next_using_id: 900,
                ..Self::default()
            }
        }
    }

    impl DropInWeaponHost for MockDropInWeaponHost {
        fn phthing_update(&mut self, time: u32) {
            self.phthing_updates.push(time);
        }

        fn frame_world_pos(&self, frame: FrameId) -> Vec3 {
            self.world_pos.get(&frame).copied().unwrap_or(Vec3::ZERO)
        }

        fn invalidate_actor(&mut self, actor: ActorId, flag: bool) {
            self.invalidated.push((actor, flag));
        }

        fn remove_temporary_actor(&mut self, actor: ActorId) {
            self.removed_temp.push(actor);
        }

        fn del_using_object(&mut self, using_object: UsingObjectId) {
            self.deleted_using.push(using_object);
        }

        fn alloc_and_add_using_object(&mut self, mut obj: UsingObject) -> UsingObjectId {
            let id = self.next_using_id;
            self.next_using_id += 1;
            obj.id = id;
            obj.item.using_object = Some(id);
            self.added_using.push(obj);
            id
        }

        fn box_placement_add(&mut self, frame: FrameId, box_number: i32) {
            self.box_placements.push((frame, box_number));
        }

        fn box_placement_recompile(&mut self) {
            self.box_recompiled += 1;
        }

        fn link_frame_to(&mut self, frame: FrameId, _parent: Option<FrameId>, _flags: u32) {
            self.unlinked.push(frame);
        }

        fn release_frame(&mut self, frame: FrameId) {
            self.released.push(frame);
        }
    }

    #[test]
    fn drop_in_weapon_update_and_change_state_paths() {
        let mut host = MockDropInWeaponHost::new();
        host.world_pos.insert(70, Vec3::new(3.0, 1.0, -4.0));

        // 1. Update moves embedded using_object to world_pos + (0, 0.4, 0).
        let mut weapon = DropInWeaponActor::new(400, 800);
        weapon.base.frame = Some(70);
        weapon.item = GameItem {
            id: 9, // Colt 1911
            clip_out: 0,
            ammo_loaded: 7,
            ammo_spare: 21,
            using_object: Some(800),
        };
        weapon.update(33, &mut host);
        assert_eq!(host.phthing_updates, vec![33]);
        assert_vec3_near(weapon.using_object.pos, Vec3::new(3.0, 1.4, -4.0), 1e-6);

        // 2. ACTSTATE_INACTIVE with weapon item promotes to standalone using object.
        weapon.base.act_state = ACTSTATE_INACTIVE;
        weapon.change_state(&mut host);
        assert_eq!(host.invalidated, vec![(400, false)]);
        assert_eq!(host.removed_temp, vec![400]);
        assert_eq!(host.deleted_using, vec![800]);
        assert_eq!(host.added_using.len(), 1);
        let standalone = host.added_using[0];
        assert_vec3_near(standalone.pos, Vec3::new(3.0, 1.4, -4.0), 1e-6);
        assert_eq!(
            standalone.radius_sq.to_bits(),
            DROP_IN_WEAPON_USING_RADIUS_SQ.to_bits()
        );
        assert!(!standalone.has_matrix);
        assert_eq!(standalone.flags, USINGF_DELETE | USINGF_FRAME);
        assert_eq!(standalone.frame, Some(70));
        assert_eq!(standalone.actor, None);
        assert_eq!(standalone.item.id, 9);
        assert_eq!(standalone.item.using_object, Some(standalone.id));

        // 3. ACTSTATE_INACTIVE with crate (GAMEITEM_NONE) calls BoxPlacementAdd + Recompile.
        let mut crate_drop = DropInWeaponActor::new(401, 801);
        crate_drop.base.frame = Some(71);
        crate_drop.item = GameItem {
            id: GAMEITEM_NONE,
            ammo_loaded: 42,
            ..GameItem::default()
        };
        crate_drop.base.act_state = ACTSTATE_INACTIVE;
        crate_drop.change_state(&mut host);
        assert_eq!(host.box_placements, vec![(71, 42)]);
        assert_eq!(host.box_recompiled, 1);

        // 4. ACTSTATE_NONE deletes using object and unlinks/releases weapon frame.
        let mut removed_weapon = DropInWeaponActor::new(402, 802);
        removed_weapon.base.frame = Some(72);
        removed_weapon.item.id = 10;
        removed_weapon.base.act_state = ACTSTATE_NONE;
        removed_weapon.change_state(&mut host);
        assert_eq!(host.deleted_using.last(), Some(&802));
        assert_eq!(host.unlinked, vec![72]);
        assert_eq!(host.released, vec![72]);
        assert_eq!(removed_weapon.base.frame, None);
    }
}
