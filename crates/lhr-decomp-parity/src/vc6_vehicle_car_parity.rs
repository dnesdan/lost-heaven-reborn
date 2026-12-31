#![forbid(unsafe_code)]
//! Day 1 VC6 Parity Port — Missing Vehicle & Car Core Functions (`Game.exe`).
//!
//! Faithful pure-std behavioral ports of all 20 missing VC6-matched functions across:
//! - `game/vehicles/C_Vehicle.cpp` (4 frame enumeration callbacks):
//!   - `CbEnumObj` (`0x004d0dd0`, RVA `0xd0dd0`)
//!   - `CbEnumObj1` (`0x004d0ea0`, RVA `0xd0ea0`)
//!   - `CbEnumObj6` (`0x004d0eb0`, RVA `0xd0eb0`)
//!   - `CbEnumCollsActiveSphere` (`0x004d1520`, RVA `0xd1520`)
//! - `game/vehicles/C_Vehicle_sounds.cpp` (1 sound-cache forwarder):
//!   - `C_Vehicle::OpenSnd` (`0x004ef0e0`, RVA `0xef0e0`)
//! - `game/vehicles/C_car.cpp` (13 AI, hit, collision & vehicle-callback functions):
//!   - `C_car::AI` (`0x0041f780`, RVA `0x1f780`)
//!   - `C_car::Hit` (`0x00423600`, RVA `0x23600`)
//!   - `C_car::Collision` (`0x00425040`, RVA `0x25040`)
//!   - `C_car::Actor_Col_Info` (`0x00425190`, RVA `0x25190`)
//!   - `C_car::Call_Collision` (`0x00425480`, RVA `0x25480`)
//!   - `C_car::Call_Collision1` (`0x004256b0`, RVA `0x256b0`)
//!   - `C_car::Actor_Filter` (`0x00425970`, RVA `0x25970`)
//!   - `C_car::Was_Collision` (`0x004259e0`, RVA `0x259e0`)
//!   - `C_car::Deform_Vehicle_Part` (`0x00426290`, RVA `0x26290`)
//!   - `C_car::Vehicle_Repair` (`0x004262c0`, RVA `0x262c0`)
//!   - `C_car::Wake_Up` (`0x00426330`, RVA `0x26330`)
//!   - `C_car::Collision_Filter_Body` (`0x00426340`, RVA `0x26340`)
//!   - `C_car::Collision_Filter_Wheel` (`0x00426d90`, RVA `0x26d90`)
//! - `game/vehicles/C_car_ex.cpp` (2 overrides delegating to `C_car`):
//!   - `C_car_ex::SaveData` (`0x0042f130`, RVA `0x2f130`)
//!   - `C_car_ex::DuplicateFrom` (`0x0042f150`, RVA `0x2f150`)

use std::ops::{Add, AddAssign, Mul, Neg, Sub, SubAssign};

// ============================================================================
// Constants (exact Game.exe / LS3DF / mafia-re VC6 values)
// ============================================================================

/// Zero-epsilon matching LS3DF `MRG_ZERO` (`ls3df.h`).
pub const MRG_ZERO: f32 = 1.0e-8;

/// Longest physics tick step in ms (`C_car.cpp:47`).
pub const CAR_MAX_STEP: u32 = 83;

/// Packed `STCars` save structure byte size (`C_car.h:352`).
pub const CAR_SAVE_SIZE: usize = 0x111d;

/// `C_car::SaveData` format version (`C_car.cpp:784`).
pub const CAR_SAVE_DATA_VERSION: i32 = 1;

/// Safety bound for frame hierarchy parent walks.
const MAX_PARENT_WALK_DEPTH: usize = 256;

// Actor types (`C_actor.h:16-55`)
pub const ACTOR_ACTOR: i32 = 1;
pub const ACTOR_PLAYER: i32 = 2;
pub const ACTOR_HUMAN: i32 = 3;
pub const ACTOR_CAR: i32 = 4;
pub const ACTOR_DOOR: i32 = 6;
pub const ACTOR_RAILWAY: i32 = 8;
pub const ACTOR_DYN_OBJECT: i32 = 9;
pub const ACTOR_DROP_OUT: i32 = 0x11;
pub const ACTOR_DON_OCAS: i32 = 0x13;
pub const ACTOR_DOG: i32 = 0x15;
pub const ACTOR_AIRPLANE: i32 = 0x16;
pub const ACTOR_PUMPER: i32 = 0x19;
pub const ACTOR_CRASH_OBJ: i32 = 0x1a;
pub const ACTOR_ENTITY: i32 = 0x1b;
pub const ACTOR_WAGON: i32 = 0x1e;
pub const ACTOR_IRENKA: i32 = 0x1f;
pub const ACTOR_BOX_NEW: i32 = 0x23;

/// `C_car_ex` actor subtype (`C_actor.h:58`).
pub const ACTORSUB_CAR_EX: i32 = 3;

// Actor states (`C_actor.h:65-67`)
pub const ACTSTATE_ACTIVE: i32 = 0;
pub const ACTSTATE_INACTIVE: i32 = 1;
pub const ACTSTATE_NONE: i32 = 2;

// Actor cutscene flags (`C_actor.h:90-94`)
pub const ACTF_CUTSCENE_PLAYED: i32 = 0x1;
pub const ACTF_CUTSCENE_RECORDED: i32 = 0x2;
pub const ACTF_CUTSCENE_PLAY: i32 = 0x4;
pub const ACTF_CUTSCENE_RECORD: i32 = 0x8;
pub const ACTF_CUTSCENE: i32 = 0x10;

// Hit types (`C_actor.h:76-85`)
pub const HIT_SHOT: i32 = 0;
pub const HIT_STROKE: i32 = 1;
pub const HIT_EXPLOSION: i32 = 2;
pub const HIT_FIRE: i32 = 3;

// Frame types (`I3d_common.h:71-90`)
pub const FRAME_VISUAL: u32 = 1;
pub const FRAME_SOUND: u32 = 4;
pub const FRAME_DUMMY: u32 = 6;
pub const FRAME_MODEL: u32 = 9;

// Surface material IDs (`g_material.h:13-22`)
pub const MAT_SIDEWALK: i32 = 3;
pub const MAT_WATER_DEATH: i32 = 31;
pub const MAT_DEATH: i32 = 40;
pub const MAT_CRASH: i32 = 41;
pub const MAT_MASLOVKA: i32 = 43;

// Collision header flags (`g_colls.h:136-146`)
pub const COLLHF_DISABLED: u32 = 0x20;
pub const COLLHF_DYNAMIC: u32 = 0x40;
pub const COLLHF_NONFACE: u32 = 0x80;
pub const COLLHF_MOVING: u32 = 0x10000;
pub const COLLHF_CONTROL_SIGNAL: u32 = 0x20000;

// Vehicle flags (`C_Vehicle.h:302-312`)
pub const VEHF_LOCKED: u32 = 0x1000_0000;

// Vehicle detail flags (`C_Vehicle.h:335-353`)
pub const VEHDETAIL_DAMAGE: u32 = 0x4000;
pub const VEHDETAIL_DEFORM: u32 = 0x8000;

// Vehicle damage flags (`C_Vehicle.h:779-785`)
pub const VEHDAMAGEF_DEFORMED: u32 = 1;
pub const VEHDAMAGEF_PARTS: u32 = 2;
pub const VEHDAMAGEF_MOTOR: u32 = 4;
pub const VEHDAMAGEF_GEARBOX: u32 = 8;

// Deform zone types & flags (`C_Vehicle.h:777-796`)
pub const DEFZONEF_HIDDEN: u16 = 1;
pub const DEFZONEF_DAMAGED: u16 = 2;
pub const DEFZONE_BODY: u16 = 1;
pub const DEFZONE_BUMPER: u16 = 2;
pub const DEFZONE_GLASS: u16 = 3;
pub const DEFZONE_MIRROR: u16 = 4;
pub const DEFZONE_LIGHT: u16 = 5;
pub const DEFZONE_WING: u16 = 6;
pub const DEFZONE_SPZ: u16 = 7;
pub const DEFZONE_DOOR: u16 = 8;
pub const DEFZONE_ROOF: u16 = 9;

// Wheel flags (`C_Vehicle.h:189-206`)
pub const WHEELF_DAMAGED: u32 = 0x1000_0000;
pub const WHEELF_DROPPED_OUT: u32 = 0x4000_0000;
pub const WHEELF_PUNCTURED: u32 = 0x8000_0000;

// Human property index (`C_human.h:20`)
pub const HUMAN_PROPERTY_ENERGY: i32 = 1;

// Water splash effect & sound IDs (`C_human.h:69-73`)
pub const SOUND_WATER_SPLASH: u32 = 0xec;
pub const PARTICLE_WATER_SPLASH: i32 = 0x25;

// Options levels (`common/settings.h:22-26`)
pub const OPTION_LOW: i32 = 0;
pub const OPTION_MEDIUM: i32 = 1;
pub const OPTION_HIGH: i32 = 2;

// LS3D result codes (`ls3df.h:22-45`)
pub const I3D_OK: u32 = 0;
pub const I3DERR_NOFILE: u32 = 0x8000_0001;
pub const I3DERR_GENERIC: u32 = 0x8000_0005;

// ============================================================================
// Core Math Types (`S_vector`, `S_matrix`, `I3D_bbox`)
// ============================================================================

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

    #[inline]
    pub const fn new(x: f32, y: f32, z: f32) -> Self {
        Self { x, y, z }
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

    /// Exact LS3DF `S_vector::Magnitude` (`I3d_math.h:254`).
    #[inline]
    pub fn magnitude(self) -> f32 {
        let sq = self.x * self.x + self.y * self.y + self.z * self.z;
        if sq < MRG_ZERO {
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
        self.normalize_from_sq(sq, false);
    }

    /// Exact `S_vector::NormalizeStepwise` (`I3d_math.h:849`, x -> y -> z sum).
    pub fn normalize_stepwise(&mut self) {
        let mut sq = self.x * self.x;
        sq += self.y * self.y;
        sq += self.z * self.z;
        self.normalize_from_sq(sq, false);
    }

    /// Exact `S_vector::NormalizeZYX` (`I3d_math.h:654`, z -> y -> x sum, f64 factor).
    pub fn normalize_zyx(&mut self) {
        let mut sq = self.z * self.z;
        sq += self.y * self.y;
        sq += self.x * self.x;
        self.normalize_from_sq(sq, true);
    }

    fn normalize_from_sq(&mut self, sq: f32, double_factor: bool) {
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
        if double_factor {
            let factor = f64::from(1.0_f32 / sq.sqrt());
            self.x = (factor * f64::from(self.x)) as f32;
            self.y = (factor * f64::from(self.y)) as f32;
            self.z = (factor * f64::from(self.z)) as f32;
        } else {
            let factor = 1.0_f32 / sq.sqrt();
            self.x *= factor;
            self.y *= factor;
            self.z *= factor;
        }
    }

    /// Exact LS3DF `S_vector::AngleTo` (`I3d_math.cpp:824`).
    pub fn angle_to(self, v: Self) -> f32 {
        let f = self.magnitude() * v.magnitude();
        if f < MRG_ZERO {
            return 0.0;
        }
        let acos_val = (self.dot(v) / f).clamp(-1.0, 1.0);
        acos_val.acos()
    }

    /// Exact LS3DF `S_vector::DistanceToLine` (`I3d_math.h:1004`).
    pub fn distance_to_line(self, p: Self, dir: Self) -> f32 {
        let len_2 = dir.magnitude2();
        if len_2 < MRG_ZERO {
            return -1.0e16;
        }
        let u = dir.dot(self - p) / len_2;
        (p + dir * u - self).magnitude()
    }

    /// Row-vector multiplication `v * m` (`I3d_math.cpp:851`).
    pub fn mul_mat(self, m: &Mat4) -> Self {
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

impl Neg for Vec3 {
    type Output = Self;
    #[inline]
    fn neg(self) -> Self {
        Self::new(-self.x, -self.y, -self.z)
    }
}

/// 4x4 affine matrix matching LS3DF `S_matrix` (`I3d_math.h`).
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

    pub fn from_translation(pos: Vec3) -> Self {
        let mut out = Self::IDENTITY;
        out.m[3][0] = pos.x;
        out.m[3][1] = pos.y;
        out.m[3][2] = pos.z;
        out
    }

    /// Exact LS3DF `S_matrix::Inverse` (`I3d_math.cpp:259`).
    pub fn inverse(&self) -> (Self, bool) {
        let mat = &self.m;
        let m00 = mat[1][1] * mat[2][2] - mat[2][1] * mat[1][2];
        let m10 = mat[2][2] * mat[1][0] - mat[2][0] * mat[1][2];
        let m20 = mat[2][1] * mat[1][0] - mat[1][1] * mat[2][0];
        let det = mat[0][0] * m00 - m10 * mat[0][1] + m20 * mat[0][2];
        if det.abs() < MRG_ZERO {
            return (Self::IDENTITY, false);
        }
        let inv_det = 1.0 / det;
        let mut out = [[0.0_f32; 4]; 4];
        out[0][0] = inv_det * m00;
        out[0][1] = -(mat[2][2] * mat[0][1] - mat[2][1] * mat[0][2]) * inv_det;
        out[0][2] = (mat[1][2] * mat[0][1] - mat[0][2] * mat[1][1]) * inv_det;
        out[0][3] = 0.0;
        out[1][0] = -inv_det * m10;
        out[1][1] = (mat[0][0] * mat[2][2] - mat[0][2] * mat[2][0]) * inv_det;
        out[1][2] = -(mat[0][0] * mat[1][2] - mat[0][2] * mat[1][0]) * inv_det;
        out[1][3] = 0.0;
        out[2][0] = inv_det * m20;
        out[2][1] = -(mat[2][1] * mat[0][0] - mat[2][0] * mat[0][1]) * inv_det;
        out[2][2] = (mat[1][1] * mat[0][0] - mat[1][0] * mat[0][1]) * inv_det;
        out[2][3] = 0.0;
        out[3][0] = -(mat[3][0] * out[0][0] + mat[3][1] * out[1][0] + mat[3][2] * out[2][0]);
        out[3][1] = -(mat[3][0] * out[0][1] + mat[3][1] * out[1][1] + mat[3][2] * out[2][1]);
        out[3][2] = -(mat[3][0] * out[0][2] + mat[3][1] * out[1][2] + mat[3][2] * out[2][2]);
        out[3][3] = 1.0;
        (Self { m: out }, true)
    }
}

/// Axis-aligned bounding box matching `I3D_bbox`.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct BBox {
    pub min: Vec3,
    pub max: Vec3,
}

// ============================================================================
// Identifiers & Enums
// ============================================================================

/// Strongly typed frame handle replacing `I3D_frame *`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct FrameId(pub u32);

/// Strongly typed actor handle replacing `C_actor *` / `C_human *` / `C_car *`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct ActorId(pub u32);

/// Strongly typed collision header handle replacing `const g_collision_header *`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct CollId(pub u32);

/// Strongly typed sound handle replacing `I3D_sound *`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct SoundId(pub u32);

/// Enumeration callback return code (`I3DENUMRET`, `I3d_common.h:174-178`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u32)]
pub enum I3dEnumRet {
    Ok = 0,
    SkipChildren = 1,
    Cancel = 2,
}

/// LS3D result code wrapper (`LS3D_RESULT`, `ls3df.h:22-45`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Ls3dResult(pub u32);

impl Ls3dResult {
    pub const OK: Self = Self(I3D_OK);
    pub const ERR_NOFILE: Self = Self(I3DERR_NOFILE);
    pub const ERR_GENERIC: Self = Self(I3DERR_GENERIC);
}

// ============================================================================
// Part 1: C_Vehicle.cpp Frame Enumeration Callbacks (4 functions)
// ============================================================================

/// Frame metadata consumed by `CbEnumObj` and `CbEnumCollsActiveSphere`.
#[derive(Debug, Clone, PartialEq)]
pub struct EnumFrame {
    pub id: FrameId,
    pub name: String,
    pub parent: Option<FrameId>,
    pub pos: Vec3,
    pub world_scale: Vec3,
    pub bbox: BBox,
}

impl Default for EnumFrame {
    fn default() -> Self {
        Self {
            id: FrameId(0),
            name: String::new(),
            parent: None,
            pos: Vec3::ZERO,
            world_scale: Vec3::new(1.0, 1.0, 1.0),
            bbox: BBox::default(),
        }
    }
}

/// Node appended to `C_Vehicle::wheel_list` by `CbEnumObj` (`S_wheel` subset).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WheelListNode {
    pub name: String,
    pub frame: FrameId,
    pub next: Option<usize>,
}

/// Arena-backed singly linked list matching `S_wheel *C_Vehicle::wheel_list`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct WheelList {
    pub head: Option<usize>,
    pub nodes: Vec<WheelListNode>,
}

impl WheelList {
    pub fn new() -> Self {
        Self::default()
    }

    /// Collects the linked-list nodes in traversal order from `head`.
    pub fn iter_order(&self) -> Vec<(FrameId, &str)> {
        let mut out = Vec::with_capacity(self.nodes.len());
        let mut cur = self.head;
        let mut steps = 0usize;
        while let Some(idx) = cur {
            if steps >= self.nodes.len() {
                break;
            }
            if let Some(node) = self.nodes.get(idx) {
                out.push((node.frame, node.name.as_str()));
                cur = node.next;
                steps += 1;
            } else {
                break;
            }
        }
        out
    }
}

/// Port of `CbEnumObj` (`game/vehicles/C_Vehicle.cpp:5699`, VA `0x004d0dd0`, RVA `0xd0dd0`).
///
/// Allocates a wheel list node holding a copy of the frame's name and frame handle,
/// appends it to the tail of `wheel_list`, and returns `I3DENUMRET_OK`.
pub fn cb_enum_obj(frm: &EnumFrame, wheel_list: &mut WheelList) -> I3dEnumRet {
    let new_idx = wheel_list.nodes.len();
    wheel_list.nodes.push(WheelListNode {
        name: frm.name.clone(),
        frame: frm.id,
        next: None,
    });
    match wheel_list.head {
        None => {
            wheel_list.head = Some(new_idx);
        }
        Some(mut last_idx) => {
            while let Some(next_idx) = wheel_list.nodes.get(last_idx).and_then(|n| n.next) {
                last_idx = next_idx;
            }
            if let Some(last) = wheel_list.nodes.get_mut(last_idx) {
                last.next = Some(new_idx);
            }
        }
    }
    I3dEnumRet::Ok
}

/// Port of `CbEnumObj1` (`game/vehicles/C_Vehicle.cpp:5725`, VA `0x004d0ea0`, RVA `0xd0ea0`).
///
/// Stores `frm` into `out` (overwriting any previous match, matching `*(I3D_frame **)user = frm`)
/// and returns `I3DENUMRET_OK`.
pub fn cb_enum_obj1(frm: FrameId, out: &mut Option<FrameId>) -> I3dEnumRet {
    *out = Some(frm);
    I3dEnumRet::Ok
}

/// Port of `CbEnumObj6` (`game/vehicles/C_Vehicle.cpp:5733`, VA `0x004d0eb0`, RVA `0xd0eb0`).
///
/// Pushes `frm` onto `out` and returns `I3DENUMRET_OK`.
pub fn cb_enum_obj6(frm: FrameId, out: &mut Vec<FrameId>) -> I3dEnumRet {
    out.push(frm);
    I3dEnumRet::Ok
}

/// Body collision emitter sphere matching `S_COLBODY_EMITOR` (`C_Vehicle.h:642-654`).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct ColBodyEmitor {
    pub frame: Option<FrameId>,
    pub pos: Vec3,
    pub track: Vec3,
    pub add_track: Vec3,
    pub start_pos: Vec3,
    pub radius: f32,
    pub particle_timer: i32,
}

/// Body collision head matching `S_COLBODY_HEAD` (`C_Vehicle.h:658-671`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ColBodyHead {
    pub emitors: Vec<ColBodyEmitor>,
    pub children: Vec<ColBodyHead>,
    pub frame: FrameId,
    pub pos: Vec3,
    pub track: Vec3,
    pub add_track: Vec3,
    pub start_pos: Vec3,
    pub radius: f32,
    pub is_box: bool,
    pub bbox: BBox,
}

/// Context struct matching `S_COL_POM` for `CbEnumCollsActiveSphere` (`C_Vehicle.h:684-693`).
#[derive(Debug)]
pub struct ColPom<'a> {
    pub name_len: usize,
    pub head: &'a mut ColBodyHead,
}

/// Port of `CbEnumCollsActiveSphere` (`game/vehicles/C_Vehicle.cpp:5801`, VA `0x004d1520`, RVA `0xd1520`).
///
/// Adds a collision sphere emitter to `pom.head` for each direct child dummy frame under
/// `pom.head.frame` whose name after `pom.name_len` does not start with `"BODYCOL"`.
pub fn cb_enum_colls_active_sphere(frm: &EnumFrame, pom: &mut ColPom<'_>) -> I3dEnumRet {
    let suffix = frm.name.as_bytes().get(pom.name_len..).unwrap_or(b"");
    if frm.parent == Some(pom.head.frame) && !suffix.starts_with(b"BODYCOL") {
        let half_height = (f64::from((frm.bbox.max.y - frm.bbox.min.y).abs()) * 0.5) as f32;
        let emitor = ColBodyEmitor {
            frame: Some(frm.id),
            pos: frm.pos,
            radius: half_height * frm.world_scale.y,
            ..ColBodyEmitor::default()
        };
        pom.head.emitors.push(emitor);
    }
    I3dEnumRet::Ok
}

// ============================================================================
// Part 2: C_Vehicle_sounds.cpp (1 function)
// ============================================================================

/// Sound cache host trait representing `sound_cache.Open(snd, name, flags, NULL, NULL, NULL)`.
pub trait SoundCacheHost {
    fn open(&mut self, snd: SoundId, name: &str, flags: u32) -> Ls3dResult;
}

/// Port of `C_Vehicle::OpenSnd` (`game/vehicles/C_Vehicle_sounds.cpp:1661`, VA `0x004ef0e0`, RVA `0xef0e0`).
///
/// Forwards the sound open request directly to `sound_cache.Open(snd, name, flags, NULL, NULL, NULL)`.
pub fn open_snd(
    sound_cache: &mut dyn SoundCacheHost,
    snd: SoundId,
    name: &str,
    flags: u32,
) -> Ls3dResult {
    sound_cache.open(snd, name, flags)
}

// ============================================================================
// Part 3: C_car.cpp & C_car_ex.cpp Supporting Data Structures & Host Traits
// ============================================================================

/// Wheel state subset touched by `C_car::AI`, `C_car::Hit`, `C_car::Collision_Filter_Body`,
/// and `C_car::Collision_Filter_Wheel`.
#[derive(Debug, Clone, PartialEq)]
pub struct CarWheel {
    pub frame: FrameId,
    pub parent: FrameId,
    pub world_pos: Vec3,
    pub contact_pos: Vec3,
    pub ground_velocity: Vec3,
    pub radius: f32,
    pub material: i32,
    pub flags: u32,
    pub energy: f32,
    pub absorb_pct: f32,
}

impl Default for CarWheel {
    fn default() -> Self {
        Self {
            frame: FrameId(0),
            parent: FrameId(0),
            world_pos: Vec3::ZERO,
            contact_pos: Vec3::ZERO,
            ground_velocity: Vec3::ZERO,
            radius: 0.35,
            material: 0,
            flags: 0,
            energy: 100.0,
            absorb_pct: 0.0,
        }
    }
}

/// Deform zone state subset touched by `C_car::Hit` (`S_DEFORM_ZONE`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct CarDeformZone {
    pub frame: FrameId,
    pub zone_type: u16,
    pub flags: u16,
    pub energy: f32,
    pub absorb_pct: f32,
}

/// Car seat state subset (`C_car::S_INPOINT`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct CarSeatInpoint {
    pub occupied: bool,
    pub owner: Option<ActorId>,
    pub damage: f32,
}

/// Dropped-part recording metadata (`S_car_dropouts`, `C_car.h:362-366`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct CarDropouts {
    pub items: Vec<(ActorId, u32)>,
    pub recording: bool,
}

/// Collision header descriptor matching `g_collision_header` (`g_colls.h:151-164`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct CollisionHeader {
    pub id: CollId,
    pub flags: u32,
    pub material: u8,
    pub frame: Option<FrameId>,
    pub owner: Option<ActorId>,
    pub owner_type: Option<i32>,
    /// Owner's `vehicle_flags` when `owner_type == Some(ACTOR_CAR)`.
    pub owner_vehicle_flags: u32,
}

/// Body response parameters returned by `GetRVelMassJ` (`C_car::Actor_Col_Info`).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct RigidBodyColParams {
    pub rel: Vec3,
    pub point_vel: Vec3,
    pub mass: f32,
    pub rot_response: Vec3,
}

/// Output of `C_car::Actor_Col_Info`.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct ActorColInfoResult {
    pub rel: Vec3,
    pub point_vel: Vec3,
    pub mass: f32,
    pub rot_response: Vec3,
    pub f2: f32,
    pub gives_way: bool,
}

/// Flash particle specification matching `S_FLASH_INIT` (`VE_Debris.h:39-51`).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct FlashInit {
    pub count: i32,
    pub pos: Vec3,
    pub drift: Option<Vec3>,
    pub dir: Vec3,
    pub dir_spread: f32,
    pub pos_spread: f32,
    pub speed_min: f32,
    pub speed_max: f32,
    pub time_min: f32,
    pub time_max: f32,
}

/// Vehicle material entry subset (`S_VEH_MATERIAL`, `C_Vehicle.h:42-56`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct VehMaterial {
    pub body_particle: i32,
}

/// Resolves `C_Vehicle::v_materials[C_Vehicle::s_material_conv_tbl[material]].body_particle`
/// safely with bounds checks.
pub fn resolve_material_body_particle(
    conv_tbl: &[u8; 256],
    materials: &[VehMaterial],
    material: u8,
) -> i32 {
    let idx = usize::from(conv_tbl[usize::from(material)]);
    materials.get(idx).map_or(-1, |m| m.body_particle)
}

/// Host callbacks required by `C_car::AI`, `Hit`, `Collision`, `Actor_Col_Info`,
/// `Call_Collision`, `Call_Collision1`, `Was_Collision`, `Deform_Vehicle_Part`,
/// `Vehicle_Repair`, and `Collision_Filter_Body`.
pub trait CarWorldHost {
    // --- Vehicle control & physics hooks ---
    fn set_brake(&mut self, value: f32);
    fn set_steer(&mut self, value: f32);
    fn set_power(&mut self, value: f32, auto_clutch: bool);
    fn set_engine_on(&mut self, on: bool, immediate: bool);
    fn lock_vehicle(&mut self, lock: bool);
    fn vehicle_tick(&mut self, time: u32);
    fn external_impuls(&mut self, impulse: Vec3, pos: Vec3, mode: i32, axis_mask: Vec3);
    fn external_force(&mut self, force: Vec3, pos: Vec3, mode: i32, axis_mask: Vec3);
    fn do_collision(
        &mut self,
        other_actor: ActorId,
        restitution: f32,
        v1: Vec3,
        v2: Vec3,
        v3: Vec3,
        f: f32,
    );
    fn deform(
        &mut self,
        pos: Vec3,
        dir: Vec3,
        radius: f32,
        force: f32,
        flags: u32,
        pos_impuls: Option<Vec3>,
    );
    fn deform_glass(&mut self, zone_index: usize, dir: Vec3);
    fn tyre_break_snd(&mut self, wheel_index: usize);
    fn update_important_variables(&mut self);
    fn prepare_drop_out(
        &mut self,
        car_id: ActorId,
        zone_index: usize,
        velocity: Vec3,
        impulse: Option<Vec3>,
    );
    fn prepare_drop_out_wheel(
        &mut self,
        car_id: ActorId,
        wheel_index: usize,
        velocity: Vec3,
        impulse: Option<Vec3>,
    );

    // --- RNG & cutscene dropout global pointer ---
    fn rand_u32(&mut self) -> u32;
    fn set_active_car_dropouts(&mut self, car_id: ActorId, recording: bool);

    // --- Scene / frame hierarchy queries ---
    fn test_col_hierarchy(&mut self, dir: Vec3, origin: Vec3, root: FrameId) -> Option<FrameId>;
    fn get_frame_actor(&self, frm: FrameId) -> Option<ActorId>;
    fn get_frame_type(&self, frm: FrameId) -> u32;
    fn get_frame_parent(&self, frm: FrameId) -> Option<FrameId>;
    fn get_frame_world_pos(&self, frm: FrameId) -> Vec3;
    fn get_frame_world_matrix(&self, frm: FrameId) -> Option<Mat4>;
    fn get_frame_pos(&self, frm: FrameId) -> Vec3;
    fn set_frame_pos_and_update(&mut self, frm: FrameId, pos: Vec3);
    fn active_camera_world_pos(&self) -> Vec3;

    // --- Actor dispatch & physics queries ---
    fn forward_actor_hit(
        &mut self,
        target: ActorId,
        hit_type: i32,
        v1: Vec3,
        v2: Vec3,
        v3: Vec3,
        f: f32,
        attacker: Option<ActorId>,
        part: u32,
        frm: Option<FrameId>,
    );
    fn actor_collision(
        &mut self,
        target: ActorId,
        car_id: ActorId,
        v1: Vec3,
        v2: Vec3,
        v3: Vec3,
        f: f32,
        frm: Option<FrameId>,
    );
    fn get_actor_type(&self, actor: ActorId) -> i32;
    fn get_actor_speed(&self, actor: ActorId) -> Vec3;
    fn get_car_velocity(&self, car: ActorId) -> Vec3;
    fn is_car_traffic(&self, car: ActorId) -> bool;
    fn get_human_property(&self, human: ActorId, prop: i32) -> f32;
    fn get_r_vel_mass_j(&self, actor: ActorId, point: Vec3, axis: Vec3) -> RigidBodyColParams;

    // --- Police (`C_shvestky`) & traffic (`C_traffic_car`) hooks ---
    fn shvestky_active(&self) -> bool;
    fn shvestky_car_illegal_path(&mut self, car_id: ActorId);
    fn shvestky_car_collision(&mut self, car_id: ActorId, coll_id: CollId, speed: f32);
    fn traffic_dostal_jsem_ranu_kachlou(&mut self, car_id: ActorId, hit_frame: FrameId);
    fn traffic_co_delas_ty_curaku(&mut self, car_id: ActorId, attacker: Option<ActorId>, val: f32);
    fn traffic_co_delas_ty_curaku1(&mut self, car_id: ActorId, attacker: Option<ActorId>, val: f32);

    // --- Debris, scratches, water, crash, spikes, control signals ---
    fn material_body_particle(&self, material: u8) -> i32;
    fn generate_debris(
        &mut self,
        pos: Vec3,
        count: i32,
        size: f32,
        speed: f32,
        time: f32,
        dir: Option<Vec3>,
    );
    fn generate_flash(&mut self, init: &FlashInit);
    fn scratch_add(&mut self, car_id: ActorId, frm: FrameId, flags: u32, v1: Vec3, v2: Vec3);
    fn scratch_delete_from_car(&mut self, car_id: ActorId);
    fn clear_frame_from_fire_hole(&mut self, frm: FrameId);
    fn create_crash_model(&mut self, frm: Option<FrameId>, dir: Vec3, vel: Vec3, scale: f32);
    fn options_particles(&self) -> i32;
    fn options_game_sounds(&self) -> i32;
    fn create_particle(
        &mut self,
        effect: i32,
        pos: Vec3,
        dir: Vec3,
        variant: i32,
        frm: Option<FrameId>,
    );
    fn set_game_failed(&mut self, failed: bool);
    fn wfall_player(&mut self);
    fn play_water_splash_sound(&mut self, pos: Vec3, sound_id: u32);
    fn irenka_zapichame_si(&mut self, irenka_id: ActorId, p0: Vec3, p1: Vec3) -> bool;
    fn destroy_control_signal(
        &mut self,
        coll_id: CollId,
        pos: Vec3,
        from: Vec3,
        vel: Vec3,
        driver: Option<ActorId>,
    );
}

/// Chunk writer abstraction for `C_car::SaveData` / `C_car_ex::SaveData`.
pub trait CarChunkWriter {
    fn write_bytes(&mut self, bytes: &[u8]);
}

/// Compression & save-struct host for `C_car::SaveData` / `C_car_ex::SaveData`.
pub trait CarSaveHost {
    /// Serializes `init_blob` into an `STCars` buffer (`CAR_SAVE_SIZE` bytes) and
    /// compresses it with `Compress(..., false)`. Returns `None` on failure.
    fn write_and_compress_save_struct(&mut self, init_blob: &[u8]) -> Option<Vec<u8>>;
}

/// Source descriptor for `C_car::DuplicateFrom` / `C_car_ex::DuplicateFrom`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CarDuplicateSource {
    pub actor_id: ActorId,
    pub actor_type: i32,
    pub init_blob: Vec<u8>,
}

/// Host callbacks for `C_car::DuplicateFrom` / `C_car_ex::DuplicateFrom`.
pub trait CarDuplicateHost {
    fn duplicate_actor_base(&mut self, dst: ActorId, src: ActorId);
    fn init_car(&mut self, dst: ActorId, init_blob: &[u8], flags: u32);
}

// ============================================================================
// Part 4: C_car Core Struct & 13 Missing Functions
// ============================================================================

/// Behavioral state of `C_car` covering the 13 missing VC6-matched methods.
#[derive(Debug, Clone, PartialEq)]
pub struct CarCore {
    pub actor_id: ActorId,
    pub actor_type: i32,
    pub act_state: i32,
    pub act_flags: i32,
    pub dead: bool,
    pub net_direct: bool,
    pub frame: FrameId,
    pub model_frame: FrameId,
    pub model_matrix: Mat4,

    // Kinematics & orientation
    pub world_pos: Vec3,
    pub velocity: Vec3,
    pub angular_velocity: Vec3,
    pub model_dir: Vec3,
    pub model_up: Vec3,
    pub model_right: Vec3,
    pub speed: f32,
    pub mass: f32,

    // Vehicle / drivetrain / steering / lock state
    pub brake_force_max: f32,
    pub forward_force_max: f32,
    pub steer_max: f32,
    pub indicator_steer_min: f32,
    pub gear: i32,
    pub vehicle_flags: u32,
    pub detail_flags: u32,
    pub damage_flags: u32,
    pub has_roof: bool,
    pub motor_cut: bool,
    pub engine_stalled: bool,
    pub wake_request: bool,

    // Engine & gearbox damage parameters
    pub motor_energy: f32,
    pub motor_max_energy: f32,
    pub motor_absorb_pct: f32,
    pub motor_min_power_factor: f32,
    pub motor_power_factor: f32,
    pub gearbox_energy: f32,
    pub gearbox_absorb_pct: f32,

    // Car body energy parameters (`C_car::car_energy_*`)
    pub car_energy_params: Vec3,
    pub car_absorb_pct: f32,
    pub car_energy: f32,
    pub car_energy_taken: bool,

    // Fuel tank & explosion state
    pub tank_pos: Vec3,
    pub tank_radius: f32,
    pub tank_hits_left: i32,
    pub explosion_pending: bool,
    pub explosion_delay: i32,

    // AI / traffic / police / door-lock / collision flags
    pub traffic_car: bool,
    pub mafia_driven: bool,
    pub driven_by_player: bool,
    pub police_watched: bool,
    pub illegal_path: bool,
    pub give_way: bool,
    pub give_way_right: bool,
    pub break_motor: bool,
    pub break_motor_period: u32,
    pub break_motor_timer: u32,
    pub break_motor_running: bool,
    pub destroy_motor: bool,
    pub destroy_motor_braking: bool,
    pub driver_killed: bool,
    pub driver_killed_steer: f32,
    pub door_lock_time: i32,
    pub door_locked: bool,
    pub locks: i32,
    pub step_scale: f32,
    pub hit_front_static: bool,
    pub hit_rear_static: bool,
    pub hit_front: bool,
    pub hit_rear: bool,
    pub shot_forwarded: bool,
    pub collision_timer: u32,
    pub collision_actor: Option<ActorId>,
    pub in_water: bool,
    pub maslovka_handled: bool,
    pub invisible: bool,
    pub collided: bool,

    // Sub-components
    pub wheels: Vec<CarWheel>,
    pub deform_zones: Vec<CarDeformZone>,
    /// Number of vehicle seats (`C_Vehicle::seats.size()`).
    pub seat_count: usize,
    /// Per-seat occupant & damage state (`C_car::v_seats`).
    pub v_seats: Vec<CarSeatInpoint>,
    pub dropouts: CarDropouts,
    /// Raw `S_CARINIT` payload for `SaveData` / `DuplicateFrom`.
    pub init_blob: Vec<u8>,
}

impl Default for CarCore {
    fn default() -> Self {
        Self {
            actor_id: ActorId(1),
            actor_type: ACTOR_CAR,
            act_state: ACTSTATE_ACTIVE,
            act_flags: 0,
            dead: false,
            net_direct: false,
            frame: FrameId(1),
            model_frame: FrameId(1),
            model_matrix: Mat4::IDENTITY,
            world_pos: Vec3::ZERO,
            velocity: Vec3::ZERO,
            angular_velocity: Vec3::ZERO,
            model_dir: Vec3::new(0.0, 0.0, 1.0),
            model_up: Vec3::new(0.0, 1.0, 0.0),
            model_right: Vec3::new(1.0, 0.0, 0.0),
            speed: 0.0,
            mass: 1400.0,
            brake_force_max: 6000.0,
            forward_force_max: 5000.0,
            steer_max: 0.7,
            indicator_steer_min: 0.2,
            gear: 0,
            vehicle_flags: 0,
            detail_flags: VEHDETAIL_DAMAGE | VEHDETAIL_DEFORM,
            damage_flags: 0,
            has_roof: true,
            motor_cut: false,
            engine_stalled: false,
            wake_request: false,
            motor_energy: 100.0,
            motor_max_energy: 100.0,
            motor_absorb_pct: 10.0,
            motor_min_power_factor: 0.2,
            motor_power_factor: 1.0,
            gearbox_energy: 100.0,
            gearbox_absorb_pct: 10.0,
            car_energy_params: Vec3::new(27.7, 3.0, 100.0),
            car_absorb_pct: 10.0,
            car_energy: 100.0,
            car_energy_taken: false,
            tank_pos: Vec3::ZERO,
            tank_radius: 0.0,
            tank_hits_left: 5,
            explosion_pending: false,
            explosion_delay: 0,
            traffic_car: false,
            mafia_driven: false,
            driven_by_player: false,
            police_watched: false,
            illegal_path: false,
            give_way: false,
            give_way_right: false,
            break_motor: false,
            break_motor_period: 0,
            break_motor_timer: 0,
            break_motor_running: false,
            destroy_motor: false,
            destroy_motor_braking: false,
            driver_killed: false,
            driver_killed_steer: 0.0,
            door_lock_time: 0,
            door_locked: false,
            locks: 0,
            step_scale: 1.0,
            hit_front_static: false,
            hit_rear_static: false,
            hit_front: false,
            hit_rear: false,
            shot_forwarded: false,
            collision_timer: 0,
            collision_actor: None,
            in_water: false,
            maslovka_handled: false,
            invisible: false,
            collided: false,
            wheels: Vec::new(),
            deform_zones: Vec::new(),
            seat_count: 0,
            v_seats: Vec::new(),
            dropouts: CarDropouts::default(),
            init_blob: Vec::new(),
        }
    }
}

impl CarCore {
    /// Returns the occupant of `seat` if `seat` is valid and occupied (`C_car::GetOwner`).
    pub fn get_owner(&self, seat: usize) -> Option<ActorId> {
        self.v_seats
            .get(seat)
            .filter(|s| s.occupied)
            .and_then(|s| s.owner)
    }

    /// Exact `C_car::DetectWheel` helper (`C_car.cpp:2547`) used by `C_car::Hit`.
    pub fn detect_wheel(
        &self,
        wheel_idx: usize,
        pos: Vec3,
        local: bool,
        frame_matrix: Option<&Mat4>,
    ) -> i32 {
        let Some(wheel) = self.wheels.get(wheel_idx) else {
            return 0;
        };
        let dist = if local {
            let mat = frame_matrix.copied().unwrap_or(Mat4::IDENTITY);
            let (inv, _) = mat.inverse();
            let mut v = pos.mul_mat(&inv);
            v.x = 0.0;
            v.magnitude()
        } else {
            (wheel.world_pos - pos).magnitude()
        };
        if dist > wheel.radius * 0.7 {
            1
        } else if dist < wheel.radius * 0.4 {
            2
        } else {
            0
        }
    }

    /// Port of `C_car::AI` (`game/vehicles/C_car.cpp:1220`, VA `0x0041f780`, RVA `0x1f780`).
    ///
    /// Handles traffic give-way braking/steering, stalling broken motors, step clamping to
    /// `CAR_MAX_STEP` (83 ms), door-lock countdown, script locks, destroyed-motor brake
    /// oscillation, killed-driver coasting, dead-car engine shutoff, vehicle physics tick,
    /// police sidewalk violation detection, and cutscene dropout recording state.
    pub fn ai(&mut self, time: u32, host: &mut dyn CarWorldHost) {
        if self.traffic_car && self.give_way {
            if self.speed > 0.2 {
                let mut x = self.brake_force_max * 0.7;
                if x > self.forward_force_max {
                    x = self.forward_force_max * 0.7;
                }
                host.set_brake((x / self.forward_force_max) * 0.4);
            }
            if self.give_way_right {
                host.set_steer(0.2);
            } else {
                host.set_steer(-0.2);
            }
        }

        if self.break_motor {
            self.break_motor_timer = self.break_motor_timer.wrapping_add(time);
            if self.break_motor_timer > self.break_motor_period {
                self.break_motor_timer = 0;
                if self.break_motor_running {
                    self.break_motor_period = (host.rand_u32() % 300) + 100;
                } else {
                    self.break_motor_period = (host.rand_u32() % 200) + 100;
                }
                self.break_motor_running = !self.break_motor_running;
            }
            if !self.break_motor_running {
                self.motor_cut = true;
                host.set_brake(0.3);
                if self.speed < 1.0 {
                    host.set_engine_on(false, false);
                }
            } else {
                self.motor_cut = false;
            }
        } else {
            self.motor_cut = false;
        }

        self.hit_front_static = false;
        self.hit_rear_static = false;
        self.hit_front = false;
        self.hit_rear = false;

        self.step_scale = 1.0;
        let mut step_time = time;
        if step_time > CAR_MAX_STEP {
            self.step_scale = (CAR_MAX_STEP as f32) / (step_time as f32);
            step_time = CAR_MAX_STEP;
        }

        self.indicator_steer_min = self.steer_max * 0.9;

        if self.door_lock_time > 0 {
            self.door_lock_time = self.door_lock_time.wrapping_sub(step_time as i32);
            if !self.door_locked {
                host.lock_vehicle(true);
                self.door_locked = true;
            }
        } else if self.door_locked {
            host.lock_vehicle(false);
            self.door_locked = false;
        }

        if self.locks > 0 {
            if self.gear >= 0 {
                host.set_power(0.0, true);
            } else {
                host.set_brake(0.0);
            }
        }

        if self.destroy_motor {
            if (!self.destroy_motor_braking && self.speed > 4.0)
                || (self.destroy_motor_braking && self.speed < 1.0)
            {
                self.destroy_motor_braking = !self.destroy_motor_braking;
            }
            if self.destroy_motor_braking {
                host.set_brake(1.0);
            }
        }

        if self.driver_killed {
            host.set_steer(self.driver_killed_steer);
            host.set_power(0.0, true);
            host.set_brake(0.0);
        }

        if self.dead {
            host.set_engine_on(false, true);
        }

        host.vehicle_tick(step_time);

        if self.police_watched && host.shvestky_active() {
            self.illegal_path = false;
            if self.wheels.iter().rev().any(|w| w.material == MAT_SIDEWALK) {
                host.shvestky_car_illegal_path(self.actor_id);
                self.illegal_path = true;
            }
        }

        self.dropouts.recording = (self.act_flags & ACTF_CUTSCENE_RECORDED) != 0;
        host.set_active_car_dropouts(self.actor_id, self.dropouts.recording);
    }

    /// Port of `C_car::Hit` (`game/vehicles/C_car.cpp:2318`, VA `0x00423600`, RVA `0x23600`).
    ///
    /// Dispatches `HIT_SHOT`, `HIT_EXPLOSION`, `HIT_STROKE`, and `HIT_FIRE`, including
    /// child-actor shot forwarding, deform-zone damage/glass breakage/dropout, wheel
    /// puncture/hub dropout, fuel-tank hit countdown, explosion impulse offsets, stroke
    /// deformation, fire burn thresholds, and traffic-driver reactions.
    pub fn hit(
        &mut self,
        hit_type: i32,
        v1: Vec3,
        v2: Vec3,
        v3: Vec3,
        f: f32,
        act: Option<ActorId>,
        u: u32,
        frm: Option<FrameId>,
        host: &mut dyn CarWorldHost,
    ) -> bool {
        match hit_type {
            HIT_SHOT => {
                let fr = match frm {
                    Some(frame_id) => frame_id,
                    None => {
                        let d = Vec3::new(v2.x - v1.x, v2.y - v1.y, v2.z - v1.z);
                        match host.test_col_hierarchy(d, v1, self.model_frame) {
                            Some(found) => found,
                            None => {
                                self.notify_traffic_hit(act, host);
                                return true;
                            }
                        }
                    }
                };

                self.shot_forwarded = false;
                let mut hit_frm = fr;
                let mut hit_actor = None;
                for _ in 0..MAX_PARENT_WALK_DEPTH {
                    if let Some(actor_id) = host.get_frame_actor(hit_frm) {
                        hit_actor = Some(actor_id);
                        break;
                    }
                    if host.get_frame_type(hit_frm) == FRAME_MODEL {
                        break;
                    }
                    match host.get_frame_parent(hit_frm) {
                        Some(parent) => hit_frm = parent,
                        None => break,
                    }
                }

                if hit_frm != self.model_frame {
                    self.shot_forwarded = true;
                    if let Some(target_actor) = hit_actor {
                        host.forward_actor_hit(
                            target_actor,
                            HIT_SHOT,
                            v1,
                            v2,
                            v3,
                            f,
                            act,
                            u,
                            Some(fr),
                        );
                    }
                    if !self.mafia_driven {
                        host.traffic_dostal_jsem_ranu_kachlou(self.actor_id, hit_frm);
                    } else {
                        host.traffic_co_delas_ty_curaku1(self.actor_id, act, 1000.0);
                    }
                    return true;
                }

                let impuls = v1 * f * 2.0;
                let pos = Vec3::new(self.world_pos.x, v2.y, self.world_pos.z);
                host.external_impuls(impuls, pos, 1, Vec3::new(1.0, 0.0, 1.0));

                if (self.detail_flags & VEHDETAIL_DAMAGE) != 0 {
                    for i in (0..self.deform_zones.len()).rev() {
                        let Some(zone) = self.deform_zones.get_mut(i) else {
                            continue;
                        };
                        if (zone.flags & DEFZONEF_HIDDEN) == 0 && zone.frame == fr {
                            zone.energy -= f - (zone.absorb_pct * 0.01) * f;
                            self.damage_flags |= VEHDAMAGEF_PARTS;
                            zone.flags |= DEFZONEF_DAMAGED;
                            if zone.energy < 0.0 {
                                zone.energy = 0.0;
                            }
                            let zone_type = zone.zone_type;
                            let zone_energy = zone.energy;
                            let zone_frame = zone.frame;
                            if zone_type == DEFZONE_GLASS {
                                host.deform_glass(i, v1);
                            } else if zone_energy <= 0.0 {
                                let impulse = v1 * 40.0;
                                let frame_world_pos = host.get_frame_world_pos(zone_frame);
                                let pv = self.velocity
                                    - self.angular_velocity.cross(frame_world_pos - self.world_pos);
                                host.prepare_drop_out(self.actor_id, i, pv, Some(impulse));
                            }
                            break;
                        }
                    }

                    let fr_parent = host.get_frame_parent(fr);
                    for i in (0..self.wheels.len()).rev() {
                        let Some(wheel_snapshot) = self.wheels.get(i).cloned() else {
                            continue;
                        };
                        if (wheel_snapshot.flags & WHEELF_DROPPED_OUT) != 0 {
                            continue;
                        }
                        let matches_wheel = wheel_snapshot.frame == fr
                            || fr_parent.is_some_and(|p| {
                                wheel_snapshot.parent == p || wheel_snapshot.frame == p
                            });
                        if matches_wheel {
                            let local = wheel_snapshot.frame != fr;
                            let mat = if local {
                                host.get_frame_world_matrix(wheel_snapshot.frame)
                            } else {
                                None
                            };
                            let hits = self.detect_wheel(i, v2, local, mat.as_ref());
                            if let Some(wheel) = self.wheels.get_mut(i) {
                                if (hits & 1) != 0 && (wheel.flags & WHEELF_PUNCTURED) == 0 {
                                    wheel.flags |= WHEELF_PUNCTURED;
                                    host.tyre_break_snd(i);
                                }
                                if (hits & 2) != 0 {
                                    wheel.energy -= f - (wheel.absorb_pct * 0.01) * f;
                                    self.damage_flags |= VEHDAMAGEF_PARTS;
                                    wheel.flags |= WHEELF_DAMAGED;
                                    if wheel.energy < 0.0 {
                                        wheel.energy = 0.0;
                                        let pv = self.velocity
                                            - self
                                                .angular_velocity
                                                .cross(wheel.world_pos - self.world_pos);
                                        host.prepare_drop_out_wheel(self.actor_id, i, pv, None);
                                    }
                                }
                            }
                        }
                    }

                    if self.tank_hits_left > 0 && self.tank_radius > 0.0 {
                        let tank = self.tank_pos.mul_mat(&self.model_matrix);
                        if tank.distance_to_line(v2, v1) < self.tank_radius {
                            self.tank_hits_left -= 1;
                            if self.tank_hits_left < 1 {
                                self.explosion_pending = true;
                                self.explosion_delay = (host.rand_u32() % 100) as i32;
                            }
                        }
                    }

                    self.wake_request = true;
                    self.act_state = ACTSTATE_ACTIVE;
                }
            }

            HIT_EXPLOSION => {
                let mut d = self.world_pos - v2;
                d.normalize();
                d = d * (f * 18.0);
                let mut p = self.world_pos;
                if d.dot(self.model_up) > 0.0 {
                    p += self.model_up * 0.25;
                } else {
                    p -= self.model_up * 0.25;
                }
                if d.dot(self.model_dir) > 0.0 {
                    p -= self.model_dir * 0.6;
                } else {
                    p += self.model_dir * 0.6;
                }
                if d.dot(self.model_right) > 0.0 {
                    p -= self.model_right * 0.4;
                } else {
                    p += self.model_right * 0.4;
                }
                host.external_impuls(d, p, 0, Vec3::new(1.0, 1.0, 1.0));

                for i in (0..self.deform_zones.len()).rev() {
                    let Some(zone) = self.deform_zones.get_mut(i) else {
                        continue;
                    };
                    if (zone.flags & DEFZONEF_HIDDEN) == 0 && zone.zone_type == DEFZONE_GLASS {
                        zone.energy -= f - (zone.absorb_pct * 0.01) * f;
                        self.damage_flags |= VEHDAMAGEF_PARTS;
                        zone.flags |= DEFZONEF_DAMAGED;
                        if zone.energy < 0.0 {
                            zone.energy = 0.0;
                        }
                        host.deform_glass(i, v1 * (f * 0.05));
                    }
                }

                if (self.detail_flags & VEHDETAIL_DAMAGE) != 0 {
                    self.motor_energy -= f - (self.motor_absorb_pct * 0.01) * f;
                    if self.motor_energy < 0.0 {
                        self.motor_energy = 0.0;
                    }
                    self.motor_power_factor = (self.motor_energy / self.motor_max_energy)
                        * (1.0 - self.motor_min_power_factor)
                        + self.motor_min_power_factor;
                    self.damage_flags |= VEHDAMAGEF_MOTOR;
                    if self.motor_energy <= 0.0 {
                        self.engine_stalled = true;
                    }
                    self.gearbox_energy -= f - (self.gearbox_absorb_pct * 0.01) * f;
                    if self.gearbox_energy < 0.0 {
                        self.gearbox_energy = 0.0;
                    }
                    self.damage_flags |= VEHDAMAGEF_GEARBOX;
                }

                let len = d.magnitude() * 10.0;
                self.car_energy -= (len - (self.car_absorb_pct * 0.01) * len)
                    / self.car_energy_params.x
                    * self.car_energy_params.z;
                if self.car_energy < 0.0 {
                    self.car_energy = 0.0;
                }
                self.car_energy_taken = true;
                self.wake_request = true;
                self.act_state = ACTSTATE_ACTIVE;
            }

            HIT_STROKE => {
                let mut n = v1;
                n.normalize();
                let pos_impuls = v1 * 10.0;
                host.deform(v2, n, 0.37, f * 350.0, 1, Some(pos_impuls));

                let mut m = v1;
                m.normalize();
                m = m * (f * 20.0);
                host.external_impuls(m, v2, 1, Vec3::new(1.0, 0.0, 1.0));

                if (self.detail_flags & VEHDETAIL_DAMAGE) != 0 && !self.car_energy_taken {
                    let e = self.mass * 4.0;
                    self.car_energy -= (e - (self.car_absorb_pct * 0.01) * e)
                        / self.car_energy_params.x
                        * self.car_energy_params.z;
                    if self.car_energy < 0.0 {
                        self.car_energy = 0.0;
                    }
                    self.car_energy_taken = true;
                }
                self.wake_request = true;
                self.act_state = ACTSTATE_ACTIVE;
            }

            HIT_FIRE => {
                if (self.detail_flags & VEHDETAIL_DAMAGE) != 0 {
                    self.motor_energy -= f - (self.motor_absorb_pct * 0.01) * f;
                    if self.motor_energy < 0.1 {
                        self.motor_energy = 0.0;
                    }
                    self.car_energy -= f - (self.car_absorb_pct * 0.01) * f;
                    if self.car_energy < 0.1 {
                        self.car_energy = 0.0;
                    }
                    self.act_state = ACTSTATE_ACTIVE;
                }
            }

            _ => {}
        }

        self.notify_traffic_hit(act, host);
        true
    }

    fn notify_traffic_hit(&self, act: Option<ActorId>, host: &mut dyn CarWorldHost) {
        if self.traffic_car && act.is_some() {
            host.traffic_co_delas_ty_curaku(self.actor_id, act, 1000.0);
            host.traffic_co_delas_ty_curaku1(self.actor_id, act, 1000.0);
        }
    }

    /// Port of `C_car::Collision` (`game/vehicles/C_car.cpp:2618`, VA `0x00425040`, RVA `0x25040`).
    ///
    /// Wakes the car, marks `collided = true`, forwards dynamic/vehicle collisions with
    /// exact restitution factors (`1.1` for dynamic objects, `1.2` for cars/railways/wagons),
    /// and applies a 500x horizontal external force at the car's centerline for player/entity bumps.
    pub fn collision(
        &mut self,
        other_actor: ActorId,
        other_type: i32,
        v1: Vec3,
        v2: Vec3,
        v3: Vec3,
        f: f32,
        _frm: Option<FrameId>,
        host: &mut dyn CarWorldHost,
    ) -> bool {
        self.act_state = ACTSTATE_ACTIVE;
        self.collided = true;
        match other_type {
            ACTOR_DYN_OBJECT => {
                host.do_collision(other_actor, 1.1, v1, v2, v3, f);
            }
            ACTOR_CAR | ACTOR_RAILWAY | ACTOR_WAGON => {
                host.do_collision(other_actor, 1.2, v1, v2, v3, f);
            }
            ACTOR_PLAYER | ACTOR_ENTITY => {
                let d = v1 - self.world_pos;
                let pos = Vec3::new(self.world_pos.x, d.y + self.world_pos.y, self.world_pos.z);
                host.external_force(v2 * 500.0, pos, 1, Vec3::new(1.0, 0.0, 1.0));
            }
            _ => {}
        }
        true
    }

    /// Port of `C_car::Actor_Col_Info` (`game/vehicles/C_car.cpp:2651`, VA `0x00425190`, RVA `0x25190`).
    ///
    /// Supplies physics collision response parameters (`rel`, `point_vel`, `mass`,
    /// `rot_response`, `f2`, and `gives_way`) for the colliding dynamic or static body.
    pub fn actor_col_info(
        other: &CollisionHeader,
        point: Vec3,
        axis: Vec3,
        host: &dyn CarWorldHost,
    ) -> Option<ActorColInfoResult> {
        let act = if (other.flags & COLLHF_DYNAMIC) != 0 {
            other.owner
        } else {
            None
        };
        if let Some(actor_id) = act {
            let actor_type = other
                .owner_type
                .unwrap_or_else(|| host.get_actor_type(actor_id));
            match actor_type {
                ACTOR_DYN_OBJECT | ACTOR_CRASH_OBJ | ACTOR_BOX_NEW => {
                    let p = host.get_r_vel_mass_j(actor_id, point, axis);
                    return Some(ActorColInfoResult {
                        rel: p.rel,
                        point_vel: p.point_vel,
                        mass: p.mass,
                        rot_response: p.rot_response,
                        f2: -1.3,
                        gives_way: false,
                    });
                }
                ACTOR_CAR => {
                    let p = host.get_r_vel_mass_j(actor_id, point, axis);
                    return Some(ActorColInfoResult {
                        rel: p.rel,
                        point_vel: p.point_vel,
                        mass: p.mass,
                        rot_response: p.rot_response,
                        f2: -1.2,
                        gives_way: true,
                    });
                }
                ACTOR_DROP_OUT => {
                    let p = host.get_r_vel_mass_j(actor_id, point, axis);
                    return Some(ActorColInfoResult {
                        rel: p.rel,
                        point_vel: p.point_vel,
                        mass: p.mass,
                        rot_response: p.rot_response,
                        f2: -1.1,
                        gives_way: false,
                    });
                }
                ACTOR_PLAYER | ACTOR_DON_OCAS | ACTOR_PUMPER | ACTOR_ENTITY => {
                    return Some(ActorColInfoResult {
                        rel: Vec3::ZERO,
                        point_vel: Vec3::ZERO,
                        mass: 80.0,
                        rot_response: Vec3::ZERO,
                        f2: -1.0,
                        gives_way: false,
                    });
                }
                ACTOR_DOG => {
                    return Some(ActorColInfoResult {
                        rel: Vec3::ZERO,
                        point_vel: Vec3::ZERO,
                        mass: 30.0,
                        rot_response: Vec3::ZERO,
                        f2: -1.0,
                        gives_way: false,
                    });
                }
                ACTOR_DOOR | ACTOR_RAILWAY | ACTOR_AIRPLANE | ACTOR_WAGON => {
                    // Falls through to the immovable 800,000 kg default below.
                }
                _ => return None,
            }
        }
        Some(ActorColInfoResult {
            rel: Vec3::ZERO,
            point_vel: Vec3::ZERO,
            mass: 800_000.0,
            rot_response: Vec3::ZERO,
            f2: -1.0,
            gives_way: true,
        })
    }

    /// Port of `C_car::Call_Collision` (`game/vehicles/C_car.cpp:2726`, VA `0x00425480`, RVA `0x25480`).
    ///
    /// Dispatches a body collision to the struck actor, notifies traffic drivers on car-car
    /// impacts (preserving the `ACTOR_CAR` fallthrough to `act->Collision(..., NULL)`), and
    /// reports the impact to the police (`C_shvestky::CarCollision`).
    pub fn call_collision(
        &self,
        other: &CollisionHeader,
        v1: Vec3,
        v2: Vec3,
        v3: Vec3,
        f: f32,
        host: &mut dyn CarWorldHost,
    ) {
        let act = if (other.flags & COLLHF_DYNAMIC) != 0 {
            other.owner
        } else {
            None
        };
        let Some(act_id) = act else {
            return;
        };
        let actor_type = other
            .owner_type
            .unwrap_or_else(|| host.get_actor_type(act_id));
        let mut dot = 0.0_f32;
        match actor_type {
            ACTOR_PLAYER | ACTOR_DON_OCAS | ACTOR_PUMPER | ACTOR_ENTITY => {
                host.actor_collision(act_id, self.actor_id, v1, self.velocity, v3, f, other.frame);
            }
            ACTOR_CAR => {
                if (self.police_watched && host.shvestky_active()) || self.driven_by_player {
                    let other_vel = host.get_car_velocity(act_id);
                    dot = (self.velocity - other_vel).magnitude();
                    dot = (dot * self.velocity.angle_to(v3).cos()).abs();
                    if host.is_car_traffic(act_id) && self.seat_count > 0 {
                        host.traffic_co_delas_ty_curaku(act_id, self.get_owner(0), dot);
                        host.traffic_co_delas_ty_curaku1(act_id, Some(self.actor_id), dot);
                    }
                }
                // Intentional fallthrough matching C++ switch (`case ACTOR_CAR:` -> `default:`).
                host.actor_collision(act_id, self.actor_id, v1, v2, v3, f, None);
            }
            _ => {
                host.actor_collision(act_id, self.actor_id, v1, v2, v3, f, None);
            }
        }
        if self.police_watched && host.shvestky_active() {
            if dot < 0.0001 {
                dot = self.speed;
            }
            host.shvestky_car_collision(self.actor_id, other.id, dot);
        }
    }

    /// Port of `C_car::Call_Collision1` (`game/vehicles/C_car.cpp:2771`, VA `0x004256b0`, RVA `0x256b0`).
    ///
    /// Soft-collision notification for humans (with a slow-speed forward-dot gate `> 0.7`
    /// below 2 m/s) and railways (subtracting railway velocity projected by `cos(AngleTo)`).
    pub fn call_collision1(
        &self,
        other: &CollisionHeader,
        v1: Vec3,
        v2: Vec3,
        v3: Vec3,
        host: &mut dyn CarWorldHost,
    ) {
        let act = if (other.flags & COLLHF_DYNAMIC) != 0 {
            other.owner
        } else {
            None
        };
        let Some(act_id) = act else {
            return;
        };
        let actor_type = other
            .owner_type
            .unwrap_or_else(|| host.get_actor_type(act_id));
        match actor_type {
            ACTOR_PLAYER | ACTOR_DON_OCAS | ACTOR_ENTITY => {
                let mut n = -v2;
                n.normalize();
                if self.speed < 2.0 {
                    let forward_dot = self.model_dir.dot(v3).abs();
                    if forward_dot.is_nan() || forward_dot <= 0.7 {
                        return;
                    }
                }
                host.actor_collision(act_id, self.actor_id, v1, v2, n, self.mass, other.frame);
            }
            ACTOR_RAILWAY => {
                let rail_vel = host.get_actor_speed(act_id);
                let vel = (self.velocity - rail_vel) * self.velocity.angle_to(v3).cos();
                host.actor_collision(act_id, self.actor_id, v1, vel, v3, self.mass, other.frame);
            }
            _ => {}
        }
    }

    /// Port of `C_car::Actor_Filter` (`game/vehicles/C_car.cpp:2814`, VA `0x00425970`, RVA `0x25970`).
    ///
    /// Returns `true` when the dynamic collision actor should block the car: doors, railways,
    /// wagons, airplanes, locked cars (`VEHF_LOCKED`), or pedestrians when speed `< 4.0` m/s.
    pub fn actor_filter(
        &self,
        other: &CollisionHeader,
        _b: &mut bool,
        host: &dyn CarWorldHost,
    ) -> bool {
        let act = if (other.flags & COLLHF_DYNAMIC) != 0 {
            other.owner
        } else {
            None
        };
        let Some(act_id) = act else {
            return false;
        };
        let actor_type = other
            .owner_type
            .unwrap_or_else(|| host.get_actor_type(act_id));
        match actor_type {
            ACTOR_DOOR | ACTOR_RAILWAY | ACTOR_WAGON | ACTOR_AIRPLANE => true,
            ACTOR_CAR => (other.owner_vehicle_flags & VEHF_LOCKED) != 0,
            ACTOR_PLAYER | ACTOR_ENTITY | ACTOR_DON_OCAS => self.speed < 4.0,
            _ => false,
        }
    }

    /// Port of `C_car::Was_Collision` (`game/vehicles/C_car.cpp:2843`, VA `0x004259e0`, RVA `0x259e0`).
    ///
    /// Processes post-impact effects: debris and spark flashes, front/rear directional hit
    /// classification, seat occupant damage (including fatal rollover on open-top cars),
    /// police collision reporting, car energy deduction, and clearing `VEHDAMAGEF_DEFORMED`.
    pub fn was_collision(
        &mut self,
        impulse: Vec3,
        _v2: Vec3,
        point: Vec3,
        _f: f32,
        rel_vel: Vec3,
        other_actor: Option<ActorId>,
        other_coll: Option<&CollisionHeader>,
        _b: bool,
        host: &mut dyn CarWorldHost,
    ) {
        let power = impulse.magnitude() / self.mass;
        let material = other_coll.map_or(0, |c| c.material);
        if other_actor.is_some() || host.material_body_particle(material) < 0 {
            let count = if power > 6.0 {
                (power as i32).min(10)
            } else {
                0
            };
            host.generate_debris(point, count, 0.05, 0.9, 6.0, None);
            let len = rel_vel.magnitude();
            if power > 5.0 {
                let fi = FlashInit {
                    count: (power as i32).min(15),
                    pos: point,
                    drift: None,
                    dir: Vec3::new(0.0, 1.0, 0.0),
                    dir_spread: 1.0,
                    pos_spread: 0.2,
                    speed_min: 6.0,
                    speed_max: 10.0,
                    time_min: 0.085,
                    time_max: 0.2,
                };
                host.generate_flash(&fi);
            } else if other_actor.is_none() && len > 2.0 {
                let t = (len / 15.0).min(1.0);
                let mut w = -rel_vel;
                w.normalize();
                w += Vec3::new(0.0, 0.5, 0.0);
                w.normalize();
                let speed_min = 4.0 * t + 2.0;
                let time_min = (1.0 - t) * 0.1 + 0.085;
                let fi = FlashInit {
                    count: ((7.0 * t) as i32).min(7),
                    pos: point,
                    drift: Some(rel_vel),
                    dir: w,
                    dir_spread: 1.0,
                    pos_spread: 0.2,
                    speed_min,
                    speed_max: speed_min + 3.0,
                    time_min,
                    time_max: time_min + 0.075,
                };
                host.generate_flash(&fi);
            }
        }

        let angle = impulse.angle_to(Vec3::new(0.0, 1.0, 0.0));
        if angle > 0.78 && angle < 2.355 {
            let dir_angle = impulse.angle_to(self.model_dir);
            if dir_angle < 0.78 {
                if other_actor.is_none() {
                    self.hit_rear_static = true;
                }
                self.hit_rear = true;
            } else if dir_angle > 2.355 {
                if other_actor.is_none() {
                    self.hit_front_static = true;
                }
                self.hit_front = true;
            }
        }

        let mut dmg = if other_actor.is_some() {
            power - 4.0
        } else {
            power - 8.3
        } * 3.71;
        let mut k = 1.0_f32;
        if impulse.angle_to(self.model_up) > 2.7 && other_actor.is_none() {
            k = 2.0;
            if !self.has_roof {
                dmg = dmg.abs();
            }
        }
        if dmg > 0.0 {
            for i in (0..self.seat_count).rev() {
                if let Some(owner_id) = self.get_owner(i) {
                    if !self.has_roof && k > 1.0 {
                        dmg = host.get_human_property(owner_id, HUMAN_PROPERTY_ENERGY) + 1.0;
                    }
                    if let Some(seat) = self.v_seats.get_mut(i) {
                        seat.damage += dmg;
                    }
                }
            }
        }

        if self.police_watched && host.shvestky_active() {
            let m = (rel_vel.magnitude() * rel_vel.angle_to(impulse).cos()).abs();
            let coll_id = other_coll.map_or(CollId(0), |c| c.id);
            host.shvestky_car_collision(self.actor_id, coll_id, m);
        }

        let impact = self.mass * power;
        self.collision_timer = 0;
        let params = self.car_energy_params;
        if impact > params.y {
            self.car_energy -=
                (impact - (self.car_absorb_pct * 0.01) * impact) / params.x * params.z;
            if self.car_energy < 0.0 {
                self.car_energy = 0.0;
            }
            self.car_energy_taken = true;
        }
        if let Some(actor_id) = other_actor {
            self.collision_actor = Some(actor_id);
        }
        self.damage_flags &= !VEHDAMAGEF_DEFORMED;
    }

    /// Port of `C_car::Deform_Vehicle_Part` (`game/vehicles/C_car.cpp:2974`, VA `0x00426290`, RVA `0x26290`).
    ///
    /// Adds a scratch mark to the deformed vehicle part frame.
    pub fn deform_vehicle_part(
        &self,
        frm: FrameId,
        flags: u32,
        v1: Vec3,
        v2: Vec3,
        _b: bool,
        host: &mut dyn CarWorldHost,
    ) {
        host.scratch_add(self.actor_id, frm, flags, v1, v2);
    }

    /// Port of `C_car::Vehicle_Repair` (`game/vehicles/C_car.cpp:2982`, VA `0x004262c0`, RVA `0x262c0`).
    ///
    /// Removes scratch marks for this car and clears fire/bullet holes from the car's frame.
    pub fn vehicle_repair(&self, host: &mut dyn CarWorldHost) {
        host.scratch_delete_from_car(self.actor_id);
        host.clear_frame_from_fire_hole(self.frame);
    }

    /// Port of `C_car::Wake_Up` (`game/vehicles/C_car.cpp:3002`, VA `0x00426330`, RVA `0x26330`).
    ///
    /// Transitions the car to `ACTSTATE_ACTIVE`.
    pub fn wake_up(&mut self) {
        self.act_state = ACTSTATE_ACTIVE;
    }

    /// Port of `C_car::Collision_Filter_Body` (`game/vehicles/C_car.cpp:3013`, VA `0x00426340`, RVA `0x26340`).
    ///
    /// Filters body collisions: shatters `MAT_CRASH` objects, handles `MAT_DEATH` and
    /// `MAT_WATER_DEATH` drowning/splash/game-fail, pushes off `MAT_MASLOVKA`, checks
    /// `ACTOR_IRENKA` spike strips against wheels, and destroys `COLLHF_CONTROL_SIGNAL`
    /// traffic lights when driving faster than 6 m/s.
    ///
    /// Returns `Some(hdr.id)` if the collision stands, or `None` if it was consumed/filtered out.
    pub fn collision_filter_body(
        &mut self,
        hdr: &CollisionHeader,
        point: Vec3,
        normal: Vec3,
        host: &mut dyn CarWorldHost,
    ) -> Option<CollId> {
        let material = i32::from(hdr.material);

        if material == MAT_CRASH {
            if self.speed > 0.1 && (hdr.flags & (COLLHF_DYNAMIC | COLLHF_NONFACE)) != 0 {
                let mut dir = Vec3::new(-self.velocity.x, -self.velocity.y, -self.velocity.z);
                dir.normalize_stepwise();
                dir = dir * 3.0 + point;
                host.create_crash_model(hdr.frame, dir, self.velocity, 2.0);
                return None;
            }
            return Some(hdr.id);
        }

        if material == MAT_DEATH {
            self.in_water = true;
            // Native checks `(uint)GetOwner(0) > 100` as a Win32 non-null guard.
            if !self.net_direct
                && self
                    .get_owner(0)
                    .is_some_and(|driver_id| host.get_actor_type(driver_id) == ACTOR_PLAYER)
            {
                host.set_game_failed(true);
                host.wfall_player();
            }
            return Some(hdr.id);
        }

        if material == MAT_WATER_DEATH {
            if !self.in_water {
                self.in_water = true;
                if host.options_particles() >= OPTION_MEDIUM {
                    host.create_particle(
                        PARTICLE_WATER_SPLASH,
                        self.world_pos,
                        Vec3::new(0.0, 0.0, 1.0),
                        0,
                        None,
                    );
                }
                if !self.net_direct
                    && self
                        .get_owner(0)
                        .is_some_and(|driver_id| host.get_actor_type(driver_id) == ACTOR_PLAYER)
                {
                    host.set_game_failed(true);
                    host.wfall_player();
                }
                if host.options_game_sounds() >= OPTION_MEDIUM {
                    let d = host.active_camera_world_pos() - point;
                    if d.magnitude2() < 900.0 {
                        host.play_water_splash_sound(point, SOUND_WATER_SPLASH);
                    }
                }
                if !self.traffic_car {
                    for i in (0..self.seat_count).rev() {
                        let Some(owner_id) = self.get_owner(i) else {
                            continue;
                        };
                        let fatal =
                            host.get_human_property(owner_id, HUMAN_PROPERTY_ENERGY) + 1.0;
                        if let Some(seat) = self.v_seats.get_mut(i) {
                            seat.damage = fatal;
                        }
                    }
                }
            }
            return None;
        }

        if material == MAT_MASLOVKA {
            if !self.maslovka_handled {
                let depth = self.world_pos.dot(normal) - point.dot(normal);
                let mut dir = Vec3::new(normal.x, 0.0, normal.z);
                dir.normalize();
                let mut f = -(dir.angle_to(self.velocity).cos()) * self.speed;
                if depth > 0.0 {
                    f -= depth * 6.0;
                    if f > 0.0 {
                        dir = dir * (f * self.mass);
                        host.external_impuls(dir, self.world_pos, 0, Vec3::new(1.0, 1.0, 1.0));
                        self.maslovka_handled = true;
                        return None;
                    }
                } else {
                    dir = dir * (self.mass * (f + 0.5));
                    host.external_impuls(dir, self.world_pos, 0, Vec3::new(1.0, 1.0, 1.0));
                    if self.collided {
                        let p = normal * -depth;
                        let cur_pos = host.get_frame_pos(self.frame);
                        host.set_frame_pos_and_update(self.frame, cur_pos + p);
                        host.update_important_variables();
                        self.maslovka_handled = true;
                        return None;
                    }
                }
            }
            self.maslovka_handled = true;
            return None;
        }

        if let Some(owner_id) = hdr.owner.filter(|_| (hdr.flags & COLLHF_DYNAMIC) != 0) {
            if self.invisible {
                return None;
            }
            let owner_type = hdr
                .owner_type
                .unwrap_or_else(|| host.get_actor_type(owner_id));
            if owner_type == ACTOR_IRENKA && !self.wheels.is_empty() {
                for i in (0..self.wheels.len()).rev() {
                    let Some(wheel) = self.wheels.get_mut(i) else {
                        continue;
                    };
                    if (wheel.flags & WHEELF_PUNCTURED) == 0
                        && host.irenka_zapichame_si(
                            owner_id,
                            wheel.contact_pos,
                            wheel.contact_pos - wheel.ground_velocity,
                        )
                    {
                        wheel.flags |= WHEELF_PUNCTURED;
                        host.tyre_break_snd(i);
                        return None;
                    }
                }
            }
            return Some(hdr.id);
        }

        if (hdr.flags & COLLHF_CONTROL_SIGNAL) != 0 && self.seat_count > 0 && self.speed > 6.0 {
            let mut from = -self.velocity;
            from.normalize_zyx();
            from = from * 3.0 + point;
            host.destroy_control_signal(hdr.id, point, from, self.velocity, self.get_owner(0));
            return None;
        }

        Some(hdr.id)
    }

    /// Port of `C_car::Collision_Filter_Wheel` (`game/vehicles/C_car.cpp:3166`, VA `0x00426d90`, RVA `0x26d90`).
    ///
    /// Records `MAT_WATER_DEATH` onto the wheel and ignores the contact; also filters out
    /// `MAT_MASLOVKA` while passing all other surfaces through.
    pub fn collision_filter_wheel(
        &mut self,
        hdr: &CollisionHeader,
        wheel: usize,
    ) -> Option<CollId> {
        let material = i32::from(hdr.material);
        if material == MAT_WATER_DEATH {
            if let Some(w) = self.wheels.get_mut(wheel) {
                w.material = MAT_WATER_DEATH;
            }
            return None;
        }
        if material != MAT_MASLOVKA {
            Some(hdr.id)
        } else {
            None
        }
    }

    /// Base `C_car::SaveData` (`C_car.cpp:780`) used by `C_car_ex::SaveData`.
    pub fn save_data_to_chunk(
        &self,
        chunk: &mut dyn CarChunkWriter,
        host: &mut dyn CarSaveHost,
    ) -> bool {
        let Some(compressed) = host.write_and_compress_save_struct(&self.init_blob) else {
            return false;
        };
        chunk.write_bytes(&CAR_SAVE_DATA_VERSION.to_le_bytes());
        chunk.write_bytes(&(compressed.len() as u32).to_le_bytes());
        chunk.write_bytes(&compressed);
        true
    }

    /// Base `C_car::DuplicateFrom` (`C_car.cpp:766`) used by `C_car_ex::DuplicateFrom`.
    pub fn duplicate_from_actor(
        &mut self,
        src: &CarDuplicateSource,
        host: &mut dyn CarDuplicateHost,
    ) {
        if src.actor_type == ACTOR_CAR {
            host.duplicate_actor_base(self.actor_id, src.actor_id);
            self.init_blob = src.init_blob.clone();
            host.init_car(self.actor_id, &self.init_blob, 0);
        }
    }
}

// ============================================================================
// Part 5: C_car_ex.cpp Overrides (2 functions)
// ============================================================================

/// Behavioral state of `C_car_ex` (truck with dynamic bed collisions).
#[derive(Debug, Clone, PartialEq)]
pub struct CarExCore {
    pub car: CarCore,
    pub subtype: i32,
}

impl Default for CarExCore {
    fn default() -> Self {
        Self {
            car: CarCore::default(),
            subtype: ACTORSUB_CAR_EX,
        }
    }
}

impl CarExCore {
    pub fn new(car: CarCore) -> Self {
        Self {
            car,
            subtype: ACTORSUB_CAR_EX,
        }
    }

    /// Port of `C_car_ex::SaveData` (`game/vehicles/C_car_ex.cpp:234`, VA `0x0042f130`, RVA `0x2f130`).
    ///
    /// Delegates directly to `C_car::SaveData(chunk)` and returns its boolean outcome.
    pub fn save_data(&self, chunk: &mut dyn CarChunkWriter, host: &mut dyn CarSaveHost) -> bool {
        self.car.save_data_to_chunk(chunk, host)
    }

    /// Port of `C_car_ex::DuplicateFrom` (`game/vehicles/C_car_ex.cpp:241`, VA `0x0042f150`, RVA `0x2f150`).
    ///
    /// Delegates directly to `C_car::DuplicateFrom(act)`.
    pub fn duplicate_from(&mut self, src: &CarDuplicateSource, host: &mut dyn CarDuplicateHost) {
        self.car.duplicate_from_actor(src, host);
    }
}

// ============================================================================
// Unit Tests
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn assert_approx(actual: f32, expected: f32, eps: f32) {
        assert!(
            (actual - expected).abs() <= eps,
            "expected {expected} +/- {eps}, got {actual}"
        );
    }

    fn assert_vec_approx(actual: Vec3, expected: Vec3, eps: f32) {
        assert_approx(actual.x, expected.x, eps);
        assert_approx(actual.y, expected.y, eps);
        assert_approx(actual.z, expected.z, eps);
    }

    #[derive(Debug, Default)]
    struct MockSoundCache {
        calls: Vec<(SoundId, String, u32)>,
        next_result: u32,
    }

    impl SoundCacheHost for MockSoundCache {
        fn open(&mut self, snd: SoundId, name: &str, flags: u32) -> Ls3dResult {
            self.calls.push((snd, name.to_string(), flags));
            Ls3dResult(self.next_result)
        }
    }

    #[derive(Debug, Default)]
    struct MockChunkWriter {
        bytes: Vec<u8>,
    }

    impl CarChunkWriter for MockChunkWriter {
        fn write_bytes(&mut self, bytes: &[u8]) {
            self.bytes.extend_from_slice(bytes);
        }
    }

    #[derive(Debug, Default)]
    struct MockSaveHost {
        fail: bool,
        seen_blobs: Vec<Vec<u8>>,
    }

    impl CarSaveHost for MockSaveHost {
        fn write_and_compress_save_struct(&mut self, init_blob: &[u8]) -> Option<Vec<u8>> {
            self.seen_blobs.push(init_blob.to_vec());
            if self.fail {
                return None;
            }
            let mut out = vec![0xCA, 0xFE];
            out.extend_from_slice(init_blob);
            Some(out)
        }
    }

    #[derive(Debug, Default)]
    struct MockDuplicateHost {
        base_dups: Vec<(ActorId, ActorId)>,
        init_cars: Vec<(ActorId, Vec<u8>, u32)>,
    }

    impl CarDuplicateHost for MockDuplicateHost {
        fn duplicate_actor_base(&mut self, dst: ActorId, src: ActorId) {
            self.base_dups.push((dst, src));
        }
        fn init_car(&mut self, dst: ActorId, init_blob: &[u8], flags: u32) {
            self.init_cars.push((dst, init_blob.to_vec(), flags));
        }
    }

    #[derive(Debug)]
    struct MockWorldHost {
        brakes: Vec<f32>,
        steers: Vec<f32>,
        powers: Vec<(f32, bool)>,
        engines: Vec<(bool, bool)>,
        vehicle_locks: Vec<bool>,
        ticks: Vec<u32>,
        impulses: Vec<(Vec3, Vec3, i32, Vec3)>,
        forces: Vec<(Vec3, Vec3, i32, Vec3)>,
        do_collisions: Vec<(ActorId, f32, Vec3, Vec3, Vec3, f32)>,
        deforms: Vec<(Vec3, Vec3, f32, f32, u32, Option<Vec3>)>,
        glass_deforms: Vec<(usize, Vec3)>,
        tyre_breaks: Vec<usize>,
        important_updates: usize,
        drop_outs: Vec<(ActorId, usize, Vec3, Option<Vec3>)>,
        drop_out_wheels: Vec<(ActorId, usize, Vec3, Option<Vec3>)>,
        rand_queue: Vec<u32>,
        rand_cursor: usize,
        active_dropouts: Vec<(ActorId, bool)>,
        hierarchy_hit: Option<FrameId>,
        frame_actors: HashMap<FrameId, ActorId>,
        frame_types: HashMap<FrameId, u32>,
        frame_parents: HashMap<FrameId, FrameId>,
        frame_world_pos: HashMap<FrameId, Vec3>,
        frame_world_mat: HashMap<FrameId, Mat4>,
        frame_local_pos: HashMap<FrameId, Vec3>,
        camera_pos: Vec3,
        forwarded_hits: Vec<(ActorId, i32, f32, Option<FrameId>)>,
        actor_collisions: Vec<(ActorId, ActorId, Vec3, Vec3, Vec3, f32, Option<FrameId>)>,
        actor_types: HashMap<ActorId, i32>,
        actor_speeds: HashMap<ActorId, Vec3>,
        car_velocities: HashMap<ActorId, Vec3>,
        traffic_cars: HashMap<ActorId, bool>,
        human_energy: HashMap<ActorId, f32>,
        r_vel_mass_j: HashMap<ActorId, RigidBodyColParams>,
        shvestky_on: bool,
        illegal_paths: Vec<ActorId>,
        police_collisions: Vec<(ActorId, CollId, f32)>,
        traffic_kachlou: Vec<(ActorId, FrameId)>,
        traffic_curaku: Vec<(ActorId, Option<ActorId>, f32)>,
        traffic_curaku1: Vec<(ActorId, Option<ActorId>, f32)>,
        material_conv_tbl: [u8; 256],
        materials: Vec<VehMaterial>,
        debris_calls: Vec<(Vec3, i32, f32, f32, f32)>,
        flashes: Vec<FlashInit>,
        scratches: Vec<(ActorId, FrameId, u32, Vec3, Vec3)>,
        scratches_deleted: Vec<ActorId>,
        fire_holes_cleared: Vec<FrameId>,
        crash_models: Vec<(Option<FrameId>, Vec3, Vec3, f32)>,
        particles_opt: i32,
        sounds_opt: i32,
        particles: Vec<(i32, Vec3, Vec3, i32)>,
        game_failed: bool,
        wfall_count: usize,
        splash_sounds: Vec<(Vec3, u32)>,
        irenka_hit_wheel: bool,
        irenka_calls: Vec<(ActorId, Vec3, Vec3)>,
        destroyed_signals: Vec<(CollId, Vec3, Vec3, Vec3, Option<ActorId>)>,
    }

    impl Default for MockWorldHost {
        fn default() -> Self {
            Self {
                brakes: Vec::new(),
                steers: Vec::new(),
                powers: Vec::new(),
                engines: Vec::new(),
                vehicle_locks: Vec::new(),
                ticks: Vec::new(),
                impulses: Vec::new(),
                forces: Vec::new(),
                do_collisions: Vec::new(),
                deforms: Vec::new(),
                glass_deforms: Vec::new(),
                tyre_breaks: Vec::new(),
                important_updates: 0,
                drop_outs: Vec::new(),
                drop_out_wheels: Vec::new(),
                rand_queue: vec![42, 17, 99],
                rand_cursor: 0,
                active_dropouts: Vec::new(),
                hierarchy_hit: None,
                frame_actors: HashMap::new(),
                frame_types: HashMap::new(),
                frame_parents: HashMap::new(),
                frame_world_pos: HashMap::new(),
                frame_world_mat: HashMap::new(),
                frame_local_pos: HashMap::new(),
                camera_pos: Vec3::ZERO,
                forwarded_hits: Vec::new(),
                actor_collisions: Vec::new(),
                actor_types: HashMap::new(),
                actor_speeds: HashMap::new(),
                car_velocities: HashMap::new(),
                traffic_cars: HashMap::new(),
                human_energy: HashMap::new(),
                r_vel_mass_j: HashMap::new(),
                shvestky_on: false,
                illegal_paths: Vec::new(),
                police_collisions: Vec::new(),
                traffic_kachlou: Vec::new(),
                traffic_curaku: Vec::new(),
                traffic_curaku1: Vec::new(),
                material_conv_tbl: [0; 256],
                materials: vec![VehMaterial { body_particle: -1 }],
                debris_calls: Vec::new(),
                flashes: Vec::new(),
                scratches: Vec::new(),
                scratches_deleted: Vec::new(),
                fire_holes_cleared: Vec::new(),
                crash_models: Vec::new(),
                particles_opt: OPTION_HIGH,
                sounds_opt: OPTION_HIGH,
                particles: Vec::new(),
                game_failed: false,
                wfall_count: 0,
                splash_sounds: Vec::new(),
                irenka_hit_wheel: false,
                irenka_calls: Vec::new(),
                destroyed_signals: Vec::new(),
            }
        }
    }

    impl CarWorldHost for MockWorldHost {
        fn set_brake(&mut self, value: f32) {
            self.brakes.push(value);
        }
        fn set_steer(&mut self, value: f32) {
            self.steers.push(value);
        }
        fn set_power(&mut self, value: f32, auto_clutch: bool) {
            self.powers.push((value, auto_clutch));
        }
        fn set_engine_on(&mut self, on: bool, immediate: bool) {
            self.engines.push((on, immediate));
        }
        fn lock_vehicle(&mut self, lock: bool) {
            self.vehicle_locks.push(lock);
        }
        fn vehicle_tick(&mut self, time: u32) {
            self.ticks.push(time);
        }
        fn external_impuls(&mut self, impulse: Vec3, pos: Vec3, mode: i32, axis_mask: Vec3) {
            self.impulses.push((impulse, pos, mode, axis_mask));
        }
        fn external_force(&mut self, force: Vec3, pos: Vec3, mode: i32, axis_mask: Vec3) {
            self.forces.push((force, pos, mode, axis_mask));
        }
        fn do_collision(
            &mut self,
            other_actor: ActorId,
            restitution: f32,
            v1: Vec3,
            v2: Vec3,
            v3: Vec3,
            f: f32,
        ) {
            self.do_collisions
                .push((other_actor, restitution, v1, v2, v3, f));
        }
        fn deform(
            &mut self,
            pos: Vec3,
            dir: Vec3,
            radius: f32,
            force: f32,
            flags: u32,
            pos_impuls: Option<Vec3>,
        ) {
            self.deforms
                .push((pos, dir, radius, force, flags, pos_impuls));
        }
        fn deform_glass(&mut self, zone_index: usize, dir: Vec3) {
            self.glass_deforms.push((zone_index, dir));
        }
        fn tyre_break_snd(&mut self, wheel_index: usize) {
            self.tyre_breaks.push(wheel_index);
        }
        fn update_important_variables(&mut self) {
            self.important_updates += 1;
        }
        fn prepare_drop_out(
            &mut self,
            car_id: ActorId,
            zone_index: usize,
            velocity: Vec3,
            impulse: Option<Vec3>,
        ) {
            self.drop_outs.push((car_id, zone_index, velocity, impulse));
        }
        fn prepare_drop_out_wheel(
            &mut self,
            car_id: ActorId,
            wheel_index: usize,
            velocity: Vec3,
            impulse: Option<Vec3>,
        ) {
            self.drop_out_wheels
                .push((car_id, wheel_index, velocity, impulse));
        }
        fn rand_u32(&mut self) -> u32 {
            let v = self
                .rand_queue
                .get(self.rand_cursor)
                .copied()
                .unwrap_or(0);
            self.rand_cursor = self.rand_cursor.wrapping_add(1);
            v
        }
        fn set_active_car_dropouts(&mut self, car_id: ActorId, recording: bool) {
            self.active_dropouts.push((car_id, recording));
        }
        fn test_col_hierarchy(
            &mut self,
            _dir: Vec3,
            _origin: Vec3,
            _root: FrameId,
        ) -> Option<FrameId> {
            self.hierarchy_hit
        }
        fn get_frame_actor(&self, frm: FrameId) -> Option<ActorId> {
            self.frame_actors.get(&frm).copied()
        }
        fn get_frame_type(&self, frm: FrameId) -> u32 {
            self.frame_types.get(&frm).copied().unwrap_or(FRAME_VISUAL)
        }
        fn get_frame_parent(&self, frm: FrameId) -> Option<FrameId> {
            self.frame_parents.get(&frm).copied()
        }
        fn get_frame_world_pos(&self, frm: FrameId) -> Vec3 {
            self.frame_world_pos
                .get(&frm)
                .copied()
                .unwrap_or(Vec3::ZERO)
        }
        fn get_frame_world_matrix(&self, frm: FrameId) -> Option<Mat4> {
            self.frame_world_mat.get(&frm).copied()
        }
        fn get_frame_pos(&self, frm: FrameId) -> Vec3 {
            self.frame_local_pos
                .get(&frm)
                .copied()
                .unwrap_or(Vec3::ZERO)
        }
        fn set_frame_pos_and_update(&mut self, frm: FrameId, pos: Vec3) {
            self.frame_local_pos.insert(frm, pos);
        }
        fn active_camera_world_pos(&self) -> Vec3 {
            self.camera_pos
        }
        fn forward_actor_hit(
            &mut self,
            target: ActorId,
            hit_type: i32,
            _v1: Vec3,
            _v2: Vec3,
            _v3: Vec3,
            f: f32,
            _attacker: Option<ActorId>,
            _part: u32,
            frm: Option<FrameId>,
        ) {
            self.forwarded_hits.push((target, hit_type, f, frm));
        }
        fn actor_collision(
            &mut self,
            target: ActorId,
            car_id: ActorId,
            v1: Vec3,
            v2: Vec3,
            v3: Vec3,
            f: f32,
            frm: Option<FrameId>,
        ) {
            self.actor_collisions
                .push((target, car_id, v1, v2, v3, f, frm));
        }
        fn get_actor_type(&self, actor: ActorId) -> i32 {
            self.actor_types.get(&actor).copied().unwrap_or(ACTOR_ACTOR)
        }
        fn get_actor_speed(&self, actor: ActorId) -> Vec3 {
            self.actor_speeds.get(&actor).copied().unwrap_or(Vec3::ZERO)
        }
        fn get_car_velocity(&self, car: ActorId) -> Vec3 {
            self.car_velocities.get(&car).copied().unwrap_or(Vec3::ZERO)
        }
        fn is_car_traffic(&self, car: ActorId) -> bool {
            self.traffic_cars.get(&car).copied().unwrap_or(false)
        }
        fn get_human_property(&self, human: ActorId, _prop: i32) -> f32 {
            self.human_energy.get(&human).copied().unwrap_or(100.0)
        }
        fn get_r_vel_mass_j(&self, actor: ActorId, _point: Vec3, _axis: Vec3) -> RigidBodyColParams {
            self.r_vel_mass_j.get(&actor).copied().unwrap_or_default()
        }
        fn shvestky_active(&self) -> bool {
            self.shvestky_on
        }
        fn shvestky_car_illegal_path(&mut self, car_id: ActorId) {
            self.illegal_paths.push(car_id);
        }
        fn shvestky_car_collision(&mut self, car_id: ActorId, coll_id: CollId, speed: f32) {
            self.police_collisions.push((car_id, coll_id, speed));
        }
        fn traffic_dostal_jsem_ranu_kachlou(&mut self, car_id: ActorId, hit_frame: FrameId) {
            self.traffic_kachlou.push((car_id, hit_frame));
        }
        fn traffic_co_delas_ty_curaku(
            &mut self,
            car_id: ActorId,
            attacker: Option<ActorId>,
            val: f32,
        ) {
            self.traffic_curaku.push((car_id, attacker, val));
        }
        fn traffic_co_delas_ty_curaku1(
            &mut self,
            car_id: ActorId,
            attacker: Option<ActorId>,
            val: f32,
        ) {
            self.traffic_curaku1.push((car_id, attacker, val));
        }
        fn material_body_particle(&self, material: u8) -> i32 {
            resolve_material_body_particle(&self.material_conv_tbl, &self.materials, material)
        }
        fn generate_debris(
            &mut self,
            pos: Vec3,
            count: i32,
            size: f32,
            speed: f32,
            time: f32,
            _dir: Option<Vec3>,
        ) {
            self.debris_calls.push((pos, count, size, speed, time));
        }
        fn generate_flash(&mut self, init: &FlashInit) {
            self.flashes.push(*init);
        }
        fn scratch_add(&mut self, car_id: ActorId, frm: FrameId, flags: u32, v1: Vec3, v2: Vec3) {
            self.scratches.push((car_id, frm, flags, v1, v2));
        }
        fn scratch_delete_from_car(&mut self, car_id: ActorId) {
            self.scratches_deleted.push(car_id);
        }
        fn clear_frame_from_fire_hole(&mut self, frm: FrameId) {
            self.fire_holes_cleared.push(frm);
        }
        fn create_crash_model(&mut self, frm: Option<FrameId>, dir: Vec3, vel: Vec3, scale: f32) {
            self.crash_models.push((frm, dir, vel, scale));
        }
        fn options_particles(&self) -> i32 {
            self.particles_opt
        }
        fn options_game_sounds(&self) -> i32 {
            self.sounds_opt
        }
        fn create_particle(
            &mut self,
            effect: i32,
            pos: Vec3,
            dir: Vec3,
            variant: i32,
            _frm: Option<FrameId>,
        ) {
            self.particles.push((effect, pos, dir, variant));
        }
        fn set_game_failed(&mut self, failed: bool) {
            self.game_failed = failed;
        }
        fn wfall_player(&mut self) {
            self.wfall_count += 1;
        }
        fn play_water_splash_sound(&mut self, pos: Vec3, sound_id: u32) {
            self.splash_sounds.push((pos, sound_id));
        }
        fn irenka_zapichame_si(&mut self, irenka_id: ActorId, p0: Vec3, p1: Vec3) -> bool {
            self.irenka_calls.push((irenka_id, p0, p1));
            self.irenka_hit_wheel
        }
        fn destroy_control_signal(
            &mut self,
            coll_id: CollId,
            pos: Vec3,
            from: Vec3,
            vel: Vec3,
            driver: Option<ActorId>,
        ) {
            self.destroyed_signals
                .push((coll_id, pos, from, vel, driver));
        }
    }

    // ------------------------------------------------------------------------
    // 1–4. C_Vehicle.cpp Enumeration Callbacks
    // ------------------------------------------------------------------------

    #[test]
    fn test_cb_enum_obj_appends_in_tail_order() {
        let mut list = WheelList::new();
        let f1 = EnumFrame {
            id: FrameId(10),
            name: "car.WHL0".to_string(),
            ..EnumFrame::default()
        };
        let f2 = EnumFrame {
            id: FrameId(11),
            name: "car.WHR0".to_string(),
            ..EnumFrame::default()
        };
        let f3 = EnumFrame {
            id: FrameId(12),
            name: "car.WHL1".to_string(),
            ..EnumFrame::default()
        };

        assert_eq!(cb_enum_obj(&f1, &mut list), I3dEnumRet::Ok);
        assert_eq!(cb_enum_obj(&f2, &mut list), I3dEnumRet::Ok);
        assert_eq!(cb_enum_obj(&f3, &mut list), I3dEnumRet::Ok);

        assert_eq!(
            list.iter_order(),
            vec![
                (FrameId(10), "car.WHL0"),
                (FrameId(11), "car.WHR0"),
                (FrameId(12), "car.WHL1"),
            ]
        );
    }

    #[test]
    fn test_cb_enum_obj1_overwrites_slot_and_returns_ok() {
        let mut out = None;
        assert_eq!(cb_enum_obj1(FrameId(5), &mut out), I3dEnumRet::Ok);
        assert_eq!(out, Some(FrameId(5)));
        assert_eq!(cb_enum_obj1(FrameId(9), &mut out), I3dEnumRet::Ok);
        assert_eq!(out, Some(FrameId(9)));
    }

    #[test]
    fn test_cb_enum_obj6_collects_all_frames() {
        let mut frames = Vec::new();
        assert_eq!(cb_enum_obj6(FrameId(1), &mut frames), I3dEnumRet::Ok);
        assert_eq!(cb_enum_obj6(FrameId(2), &mut frames), I3dEnumRet::Ok);
        assert_eq!(cb_enum_obj6(FrameId(3), &mut frames), I3dEnumRet::Ok);
        assert_eq!(frames, vec![FrameId(1), FrameId(2), FrameId(3)]);
    }

    #[test]
    fn test_cb_enum_colls_active_sphere_filters_parent_and_bodycol_prefix() {
        let mut head = ColBodyHead {
            frame: FrameId(100),
            ..ColBodyHead::default()
        };
        let mut pom = ColPom {
            name_len: 4, // "car."
            head: &mut head,
        };

        let matching = EnumFrame {
            id: FrameId(101),
            name: "car.SPHERE0".to_string(),
            parent: Some(FrameId(100)),
            pos: Vec3::new(1.0, 2.0, 3.0),
            world_scale: Vec3::new(1.0, 2.0, 1.0),
            bbox: BBox {
                min: Vec3::new(-1.0, -0.5, -1.0),
                max: Vec3::new(1.0, 1.5, 1.0),
            },
        };
        let skipped_bodycol = EnumFrame {
            id: FrameId(102),
            name: "car.BODYCOL_CHILD".to_string(),
            parent: Some(FrameId(100)),
            ..EnumFrame::default()
        };
        let skipped_parent = EnumFrame {
            id: FrameId(103),
            name: "car.SPHERE1".to_string(),
            parent: Some(FrameId(999)),
            ..EnumFrame::default()
        };

        assert_eq!(cb_enum_colls_active_sphere(&matching, &mut pom), I3dEnumRet::Ok);
        assert_eq!(
            cb_enum_colls_active_sphere(&skipped_bodycol, &mut pom),
            I3dEnumRet::Ok
        );
        assert_eq!(
            cb_enum_colls_active_sphere(&skipped_parent, &mut pom),
            I3dEnumRet::Ok
        );

        assert_eq!(head.emitors.len(), 1);
        assert_eq!(head.emitors[0].frame, Some(FrameId(101)));
        assert_vec_approx(head.emitors[0].pos, Vec3::new(1.0, 2.0, 3.0), 1e-6);
        // |1.5 - (-0.5)| * 0.5 * 2.0 = 2.0
        assert_approx(head.emitors[0].radius, 2.0, 1e-6);
    }

    // ------------------------------------------------------------------------
    // 5. C_Vehicle_sounds.cpp OpenSnd
    // ------------------------------------------------------------------------

    #[test]
    fn test_open_snd_forwards_to_sound_cache() {
        let mut cache = MockSoundCache {
            calls: Vec::new(),
            next_result: I3D_OK,
        };
        let res = open_snd(&mut cache, SoundId(7), "PNEU_PUNC.WAV", 0x10);
        assert_eq!(res, Ls3dResult::OK);
        assert_eq!(
            cache.calls,
            vec![(SoundId(7), "PNEU_PUNC.WAV".to_string(), 0x10)]
        );

        cache.next_result = I3DERR_NOFILE;
        assert_eq!(
            open_snd(&mut cache, SoundId(8), "MISSING.WAV", 0),
            Ls3dResult::ERR_NOFILE
        );
    }

    // ------------------------------------------------------------------------
    // 6. C_car::AI
    // ------------------------------------------------------------------------

    #[test]
    fn test_car_ai_give_way_clamp_locks_motor_and_sidewalk_police() {
        let mut host = MockWorldHost {
            shvestky_on: true,
            rand_queue: vec![50],
            ..MockWorldHost::default()
        };
        let mut car = CarCore {
            traffic_car: true,
            give_way: true,
            give_way_right: true,
            speed: 5.0,
            brake_force_max: 8000.0, // *0.7 = 5600 > forward_force_max(5000) -> clamped to 3500
            forward_force_max: 5000.0,
            steer_max: 0.8,
            break_motor: true,
            break_motor_period: 100,
            break_motor_timer: 60,
            break_motor_running: true,
            door_lock_time: 50,
            door_locked: false,
            locks: 1,
            gear: 1,
            destroy_motor: true,
            destroy_motor_braking: false,
            driver_killed: true,
            driver_killed_steer: -0.35,
            dead: true,
            police_watched: true,
            act_flags: ACTF_CUTSCENE_RECORDED,
            hit_front: true,
            hit_rear_static: true,
            wheels: vec![
                CarWheel {
                    material: 1,
                    ..CarWheel::default()
                },
                CarWheel {
                    material: MAT_SIDEWALK,
                    ..CarWheel::default()
                },
            ],
            ..CarCore::default()
        };

        car.ai(100, &mut host);

        // Give-way clamped brake: (5000 * 0.7 / 5000) * 0.4 = 0.28
        assert_approx(host.brakes[0], 0.28, 1e-6);
        assert_approx(host.steers[0], 0.2, 1e-6);
        // Break motor toggled running -> false using unclamped time (60+100 > 100)
        assert!(car.motor_cut);
        assert!(!car.break_motor_running);
        assert_eq!(car.break_motor_period, 150); // 50 % 300 + 100
        assert_approx(host.brakes[1], 0.3, 1e-6);
        // Hit flags cleared
        assert!(!car.hit_front);
        assert!(!car.hit_rear_static);
        // Time clamped to CAR_MAX_STEP (83)
        assert_approx(car.step_scale, 83.0 / 100.0, 1e-6);
        assert_eq!(host.ticks, vec![83]);
        assert_approx(car.indicator_steer_min, 0.72, 1e-6);
        // Door locked & decremented by clamped step_time
        assert!(car.door_locked);
        assert_eq!(car.door_lock_time, 50 - 83);
        assert_eq!(host.vehicle_locks, vec![true]);
        // Locks > 0 in forward gear -> SetPower(0, true)
        assert_eq!(host.powers[0], (0.0, true));
        // Destroy motor toggled braking on (speed 5 > 4)
        assert!(car.destroy_motor_braking);
        // Driver killed steer/power/brake
        assert_approx(*host.steers.last().unwrap_or(&0.0), -0.35, 1e-6);
        // Dead engine shutoff
        assert_eq!(host.engines, vec![(false, true)]);
        // Police sidewalk violation detected
        assert!(car.illegal_path);
        assert_eq!(host.illegal_paths, vec![car.actor_id]);
        // Recording flag updated
        assert!(car.dropouts.recording);
        assert_eq!(host.active_dropouts, vec![(car.actor_id, true)]);

        // Next tick unlocks door since door_lock_time <= 0
        car.dead = false;
        car.break_motor = false;
        car.ai(20, &mut host);
        assert!(!car.door_locked);
        assert!(!car.motor_cut);
        assert_eq!(host.vehicle_locks, vec![true, false]);
    }

    // ------------------------------------------------------------------------
    // 7. C_car::Hit
    // ------------------------------------------------------------------------

    #[test]
    fn test_car_hit_shot_forwarding_to_child_actor() {
        let mut host = MockWorldHost::default();
        host.frame_actors.insert(FrameId(50), ActorId(77));
        host.frame_parents.insert(FrameId(51), FrameId(50));
        let mut car = CarCore {
            model_frame: FrameId(1),
            mafia_driven: false,
            ..CarCore::default()
        };

        let ok = car.hit(
            HIT_SHOT,
            Vec3::new(0.0, 0.0, 1.0),
            Vec3::new(0.0, 1.0, 2.0),
            Vec3::ZERO,
            25.0,
            Some(ActorId(2)),
            5,
            Some(FrameId(51)),
            &mut host,
        );
        assert!(ok);
        assert!(car.shot_forwarded);
        assert_eq!(
            host.forwarded_hits,
            vec![(ActorId(77), HIT_SHOT, 25.0, Some(FrameId(51)))]
        );
        assert_eq!(host.traffic_kachlou, vec![(car.actor_id, FrameId(50))]);
        assert!(host.impulses.is_empty());
    }

    #[test]
    fn test_car_hit_shot_deform_zone_wheel_and_tank() {
        let mut host = MockWorldHost {
            rand_queue: vec![137],
            ..MockWorldHost::default()
        };
        host.frame_types.insert(FrameId(1), FRAME_MODEL);
        host.frame_parents.insert(FrameId(20), FrameId(1));
        host.frame_world_pos
            .insert(FrameId(20), Vec3::new(1.0, 0.5, 2.0));
        host.frame_parents.insert(FrameId(30), FrameId(1));

        let mut car = CarCore {
            model_frame: FrameId(1),
            traffic_car: true,
            tank_pos: Vec3::new(0.0, 0.0, 5.0),
            tank_radius: 1.0,
            tank_hits_left: 1,
            deform_zones: vec![CarDeformZone {
                frame: FrameId(20),
                zone_type: DEFZONE_BUMPER,
                flags: 0,
                energy: 10.0,
                absorb_pct: 20.0,
            }],
            wheels: vec![CarWheel {
                frame: FrameId(30),
                parent: FrameId(31),
                world_pos: Vec3::new(0.0, 0.0, 0.0),
                radius: 1.0,
                energy: 10.0,
                absorb_pct: 0.0,
                ..CarWheel::default()
            }],
            ..CarCore::default()
        };

        // Shot hits bumper zone (20 dmg * 0.8 = 16 -> drops bumper) and fuel tank on line
        car.hit(
            HIT_SHOT,
            Vec3::new(0.0, 0.0, 1.0),
            Vec3::new(0.0, 0.0, 0.0),
            Vec3::ZERO,
            20.0,
            Some(ActorId(2)),
            0,
            Some(FrameId(20)),
            &mut host,
        );
        assert!(!car.shot_forwarded);
        assert_approx(car.deform_zones[0].energy, 0.0, 1e-6);
        assert_eq!(car.deform_zones[0].flags & DEFZONEF_DAMAGED, DEFZONEF_DAMAGED);
        assert_eq!(host.drop_outs.len(), 1);
        assert!(car.explosion_pending);
        assert_eq!(car.explosion_delay, 37); // 137 % 100
        assert_eq!(host.traffic_curaku.len(), 1);
        assert_eq!(host.traffic_curaku1.len(), 1);

        // Shot hits outer tyre (dist = 0.85 > 0.7 * 1.0 -> puncture)
        car.hit(
            HIT_SHOT,
            Vec3::new(1.0, 0.0, 0.0),
            Vec3::new(0.85, 0.0, 0.0),
            Vec3::ZERO,
            5.0,
            None,
            0,
            Some(FrameId(30)),
            &mut host,
        );
        assert_ne!(car.wheels[0].flags & WHEELF_PUNCTURED, 0);
        assert_eq!(host.tyre_breaks, vec![0]);

        // Shot hits wheel hub (dist = 0.1 < 0.4 * 1.0 -> energy < 0 -> wheel drops out)
        car.hit(
            HIT_SHOT,
            Vec3::new(1.0, 0.0, 0.0),
            Vec3::new(0.1, 0.0, 0.0),
            Vec3::ZERO,
            15.0,
            None,
            0,
            Some(FrameId(30)),
            &mut host,
        );
        assert_approx(car.wheels[0].energy, 0.0, 1e-6);
        assert_ne!(car.wheels[0].flags & WHEELF_DAMAGED, 0);
        assert_eq!(host.drop_out_wheels.len(), 1);
    }

    #[test]
    fn test_car_hit_explosion_stroke_and_fire() {
        let mut host = MockWorldHost::default();
        let mut car = CarCore {
            world_pos: Vec3::new(0.0, 1.0, 0.0),
            deform_zones: vec![CarDeformZone {
                frame: FrameId(10),
                zone_type: DEFZONE_GLASS,
                flags: 0,
                energy: 50.0,
                absorb_pct: 10.0,
            }],
            ..CarCore::default()
        };

        // Explosion from below/front/left
        car.hit(
            HIT_EXPLOSION,
            Vec3::new(0.0, 0.0, 1.0),
            Vec3::new(0.0, 0.0, 0.0),
            Vec3::ZERO,
            20.0,
            None,
            0,
            None,
            &mut host,
        );
        assert_eq!(host.impulses.len(), 1);
        assert_eq!(host.glass_deforms.len(), 1);
        assert_approx(car.motor_energy, 82.0, 1e-5);
        assert_approx(car.gearbox_energy, 82.0, 1e-5);
        assert_ne!(car.damage_flags & (VEHDAMAGEF_MOTOR | VEHDAMAGEF_GEARBOX), 0);
        assert!(car.car_energy_taken);

        // Stroke while car_energy_taken is true -> deforms & applies impulse, skips car_energy deduction
        let energy_before = car.car_energy;
        car.hit(
            HIT_STROKE,
            Vec3::new(0.0, 0.0, 2.0),
            Vec3::new(0.0, 1.0, 1.0),
            Vec3::ZERO,
            3.0,
            None,
            0,
            None,
            &mut host,
        );
        assert_eq!(host.deforms.len(), 1);
        assert_approx(host.deforms[0].2, 0.37, 1e-6);
        assert_approx(host.deforms[0].3, 1050.0, 1e-5);
        assert_approx(car.car_energy, energy_before, 1e-6);

        // Fire clamps values below 0.1 down to 0.0
        car.motor_energy = 1.0;
        car.car_energy = 1.0;
        car.motor_absorb_pct = 0.0;
        car.car_absorb_pct = 0.0;
        car.hit(
            HIT_FIRE,
            Vec3::ZERO,
            Vec3::ZERO,
            Vec3::ZERO,
            0.95,
            None,
            0,
            None,
            &mut host,
        );
        assert_approx(car.motor_energy, 0.0, 1e-6);
        assert_approx(car.car_energy, 0.0, 1e-6);
    }

    // ------------------------------------------------------------------------
    // 8. C_car::Collision
    // ------------------------------------------------------------------------

    #[test]
    fn test_car_collision_dispatches_by_actor_type() {
        let mut host = MockWorldHost::default();
        let mut car = CarCore {
            act_state: ACTSTATE_INACTIVE,
            world_pos: Vec3::new(10.0, 2.0, 20.0),
            ..CarCore::default()
        };

        assert!(car.collision(
            ActorId(3),
            ACTOR_DYN_OBJECT,
            Vec3::ZERO,
            Vec3::ZERO,
            Vec3::ZERO,
            5.0,
            None,
            &mut host,
        ));
        assert_eq!(car.act_state, ACTSTATE_ACTIVE);
        assert!(car.collided);
        assert_approx(host.do_collisions[0].1, 1.1, 1e-6);

        car.collision(
            ActorId(4),
            ACTOR_RAILWAY,
            Vec3::ZERO,
            Vec3::ZERO,
            Vec3::ZERO,
            9.0,
            None,
            &mut host,
        );
        assert_approx(host.do_collisions[1].1, 1.2, 1e-6);

        car.collision(
            ActorId(5),
            ACTOR_PLAYER,
            Vec3::new(12.0, 3.5, 22.0),
            Vec3::new(1.0, 0.0, 0.0),
            Vec3::ZERO,
            1.0,
            None,
            &mut host,
        );
        assert_eq!(host.forces.len(), 1);
        assert_vec_approx(host.forces[0].0, Vec3::new(500.0, 0.0, 0.0), 1e-5);
        assert_vec_approx(host.forces[0].1, Vec3::new(10.0, 3.5, 20.0), 1e-5);
    }

    // ------------------------------------------------------------------------
    // 9. C_car::Actor_Col_Info
    // ------------------------------------------------------------------------

    #[test]
    fn test_actor_col_info_all_categories() {
        let mut host = MockWorldHost::default();
        let dyn_params = RigidBodyColParams {
            rel: Vec3::new(0.1, 0.2, 0.3),
            point_vel: Vec3::new(1.0, 0.0, 0.0),
            mass: 500.0,
            rot_response: Vec3::new(0.0, 0.5, 0.0),
        };
        host.r_vel_mass_j.insert(ActorId(10), dyn_params);

        let hdr_car = CollisionHeader {
            flags: COLLHF_DYNAMIC,
            owner: Some(ActorId(10)),
            owner_type: Some(ACTOR_CAR),
            ..CollisionHeader::default()
        };
        let res = CarCore::actor_col_info(&hdr_car, Vec3::ZERO, Vec3::ZERO, &host);
        assert!(res.is_some());
        if let Some(info) = res {
            assert_approx(info.f2, -1.2, 1e-6);
            assert!(info.gives_way);
            assert_approx(info.mass, 500.0, 1e-6);
        }

        let hdr_human = CollisionHeader {
            flags: COLLHF_DYNAMIC,
            owner: Some(ActorId(11)),
            owner_type: Some(ACTOR_ENTITY),
            ..CollisionHeader::default()
        };
        if let Some(info) = CarCore::actor_col_info(&hdr_human, Vec3::ZERO, Vec3::ZERO, &host) {
            assert_approx(info.mass, 80.0, 1e-6);
            assert!(!info.gives_way);
        } else {
            panic!("expected entity collision info");
        }

        let hdr_dog = CollisionHeader {
            flags: COLLHF_DYNAMIC,
            owner: Some(ActorId(12)),
            owner_type: Some(ACTOR_DOG),
            ..CollisionHeader::default()
        };
        if let Some(info) = CarCore::actor_col_info(&hdr_dog, Vec3::ZERO, Vec3::ZERO, &host) {
            assert_approx(info.mass, 30.0, 1e-6);
        } else {
            panic!("expected dog collision info");
        }

        let hdr_door = CollisionHeader {
            flags: COLLHF_DYNAMIC,
            owner: Some(ActorId(13)),
            owner_type: Some(ACTOR_DOOR),
            ..CollisionHeader::default()
        };
        if let Some(info) = CarCore::actor_col_info(&hdr_door, Vec3::ZERO, Vec3::ZERO, &host) {
            assert_approx(info.mass, 800_000.0, 1e-3);
            assert!(info.gives_way);
        } else {
            panic!("expected door fallthrough info");
        }

        let hdr_unknown = CollisionHeader {
            flags: COLLHF_DYNAMIC,
            owner: Some(ActorId(14)),
            owner_type: Some(ACTOR_IRENKA),
            ..CollisionHeader::default()
        };
        assert!(CarCore::actor_col_info(&hdr_unknown, Vec3::ZERO, Vec3::ZERO, &host).is_none());
    }

    // ------------------------------------------------------------------------
    // 10. C_car::Call_Collision
    // ------------------------------------------------------------------------

    #[test]
    fn test_call_collision_car_fallthrough_and_police_report() {
        let mut host = MockWorldHost {
            shvestky_on: true,
            ..MockWorldHost::default()
        };
        host.car_velocities
            .insert(ActorId(20), Vec3::new(0.0, 0.0, 2.0));
        host.traffic_cars.insert(ActorId(20), true);

        let car = CarCore {
            actor_id: ActorId(1),
            police_watched: true,
            driven_by_player: true,
            velocity: Vec3::new(0.0, 0.0, 10.0),
            speed: 10.0,
            seat_count: 2,
            v_seats: vec![CarSeatInpoint {
                occupied: true,
                owner: Some(ActorId(99)),
                damage: 0.0,
            }],
            ..CarCore::default()
        };
        let other = CollisionHeader {
            id: CollId(44),
            flags: COLLHF_DYNAMIC,
            owner: Some(ActorId(20)),
            owner_type: Some(ACTOR_CAR),
            frame: Some(FrameId(88)),
            ..CollisionHeader::default()
        };

        car.call_collision(
            &other,
            Vec3::new(1.0, 0.0, 0.0),
            Vec3::new(2.0, 0.0, 0.0),
            Vec3::new(0.0, 0.0, 1.0),
            3.0,
            &mut host,
        );

        assert_eq!(host.traffic_curaku.len(), 1);
        assert_approx(host.traffic_curaku[0].2, 8.0, 1e-5);
        assert_eq!(host.traffic_curaku[0].1, Some(ActorId(99)));
        // Fallthrough passes None for frame
        assert_eq!(host.actor_collisions.len(), 1);
        assert_eq!(host.actor_collisions[0].6, None);
        // Police notified with computed dot (8.0)
        assert_eq!(host.police_collisions.len(), 1);
        assert_approx(host.police_collisions[0].2, 8.0, 1e-5);
    }

    // ------------------------------------------------------------------------
    // 11. C_car::Call_Collision1
    // ------------------------------------------------------------------------

    #[test]
    fn test_call_collision1_slow_human_gate_and_railway() {
        let mut host = MockWorldHost::default();
        host.actor_speeds
            .insert(ActorId(30), Vec3::new(0.0, 0.0, 4.0));

        let car = CarCore {
            speed: 1.0,
            mass: 1500.0,
            model_dir: Vec3::new(0.0, 0.0, 1.0),
            velocity: Vec3::new(0.0, 0.0, 10.0),
            ..CarCore::default()
        };
        let human = CollisionHeader {
            flags: COLLHF_DYNAMIC,
            owner: Some(ActorId(2)),
            owner_type: Some(ACTOR_PLAYER),
            frame: Some(FrameId(5)),
            ..CollisionHeader::default()
        };

        // Sideways normal at speed < 2.0 is rejected (dot = 0.0 <= 0.7)
        car.call_collision1(
            &human,
            Vec3::ZERO,
            Vec3::new(0.0, 0.0, 2.0),
            Vec3::new(1.0, 0.0, 0.0),
            &mut host,
        );
        assert!(host.actor_collisions.is_empty());

        // Head-on normal passes (dot = 1.0 > 0.7)
        car.call_collision1(
            &human,
            Vec3::ZERO,
            Vec3::new(0.0, 0.0, 2.0),
            Vec3::new(0.0, 0.0, 1.0),
            &mut host,
        );
        assert_eq!(host.actor_collisions.len(), 1);
        assert_vec_approx(host.actor_collisions[0].4, Vec3::new(0.0, 0.0, -1.0), 1e-5);

        // Railway subtracts rail velocity and scales by cos(angle)
        let rail = CollisionHeader {
            flags: COLLHF_DYNAMIC,
            owner: Some(ActorId(30)),
            owner_type: Some(ACTOR_RAILWAY),
            frame: Some(FrameId(6)),
            ..CollisionHeader::default()
        };
        car.call_collision1(
            &rail,
            Vec3::ZERO,
            Vec3::ZERO,
            Vec3::new(0.0, 0.0, 1.0),
            &mut host,
        );
        assert_eq!(host.actor_collisions.len(), 2);
        assert_vec_approx(host.actor_collisions[1].3, Vec3::new(0.0, 0.0, 6.0), 1e-5);
    }

    // ------------------------------------------------------------------------
    // 12. C_car::Actor_Filter
    // ------------------------------------------------------------------------

    #[test]
    fn test_actor_filter_rules() {
        let host = MockWorldHost::default();
        let mut flag = false;
        let slow_car = CarCore {
            speed: 3.5,
            ..CarCore::default()
        };
        let fast_car = CarCore {
            speed: 5.0,
            ..CarCore::default()
        };

        let door = CollisionHeader {
            flags: COLLHF_DYNAMIC,
            owner: Some(ActorId(1)),
            owner_type: Some(ACTOR_DOOR),
            ..CollisionHeader::default()
        };
        assert!(fast_car.actor_filter(&door, &mut flag, &host));

        let locked_car = CollisionHeader {
            flags: COLLHF_DYNAMIC,
            owner: Some(ActorId(2)),
            owner_type: Some(ACTOR_CAR),
            owner_vehicle_flags: VEHF_LOCKED,
            ..CollisionHeader::default()
        };
        assert!(fast_car.actor_filter(&locked_car, &mut flag, &host));

        let unlocked_car = CollisionHeader {
            owner_vehicle_flags: 0,
            ..locked_car
        };
        assert!(!fast_car.actor_filter(&unlocked_car, &mut flag, &host));

        let ped = CollisionHeader {
            flags: COLLHF_DYNAMIC,
            owner: Some(ActorId(3)),
            owner_type: Some(ACTOR_ENTITY),
            ..CollisionHeader::default()
        };
        assert!(slow_car.actor_filter(&ped, &mut flag, &host));
        assert!(!fast_car.actor_filter(&ped, &mut flag, &host));
    }

    // ------------------------------------------------------------------------
    // 13. C_car::Was_Collision
    // ------------------------------------------------------------------------

    #[test]
    fn test_was_collision_debris_flashes_direction_roof_and_energy() {
        let mut host = MockWorldHost {
            shvestky_on: true,
            ..MockWorldHost::default()
        };
        host.human_energy.insert(ActorId(55), 80.0);

        let mut car = CarCore {
            mass: 1000.0,
            has_roof: false,
            police_watched: true,
            damage_flags: VEHDAMAGEF_DEFORMED | VEHDAMAGEF_PARTS,
            collision_timer: 500,
            seat_count: 1,
            v_seats: vec![CarSeatInpoint {
                occupied: true,
                owner: Some(ActorId(55)),
                damage: 0.0,
            }],
            ..CarCore::default()
        };

        // Heavy downward rollover against static surface (impulse = -Y -> angle_to(up) = PI > 2.7)
        let coll = CollisionHeader {
            id: CollId(9),
            material: 0,
            ..CollisionHeader::default()
        };
        car.was_collision(
            Vec3::new(0.0, -7000.0, 0.0), // power = 7.0 -> debris count 7, flash count 7
            Vec3::ZERO,
            Vec3::new(1.0, 0.0, 0.0),
            0.0,
            Vec3::new(0.0, -5.0, 0.0),
            None,
            Some(&coll),
            false,
            &mut host,
        );

        assert_eq!(host.debris_calls.len(), 1);
        assert_eq!(host.debris_calls[0].1, 7);
        assert_eq!(host.flashes.len(), 1);
        assert_eq!(host.flashes[0].count, 7);
        // Open-top rollover deals lethal occupant damage (80 + 1 = 81)
        assert_approx(car.v_seats[0].damage, 81.0, 1e-5);
        assert_eq!(car.collision_timer, 0);
        assert!(car.car_energy_taken);
        assert_eq!(car.damage_flags, VEHDAMAGEF_PARTS); // VEHDAMAGEF_DEFORMED cleared
        assert_eq!(host.police_collisions.len(), 1);

        // Front static scrape (impulse = -Z opposite model_dir +Z -> angle = PI > 2.355)
        car.was_collision(
            Vec3::new(0.0, 0.0, -2000.0), // power = 2.0 <= 5.0, rel_vel len = 6.0 > 2.0 -> scrape flash
            Vec3::ZERO,
            Vec3::ZERO,
            0.0,
            Vec3::new(0.0, 0.0, 6.0),
            None,
            Some(&coll),
            false,
            &mut host,
        );
        assert!(car.hit_front_static);
        assert!(car.hit_front);
        assert_eq!(host.flashes.len(), 2);
        assert!(host.flashes[1].drift.is_some());
    }

    // ------------------------------------------------------------------------
    // 14–16. Deform_Vehicle_Part, Vehicle_Repair, Wake_Up
    // ------------------------------------------------------------------------

    #[test]
    fn test_deform_part_repair_and_wake_up() {
        let mut host = MockWorldHost::default();
        let mut car = CarCore {
            actor_id: ActorId(42),
            frame: FrameId(77),
            act_state: ACTSTATE_INACTIVE,
            ..CarCore::default()
        };

        car.deform_vehicle_part(
            FrameId(12),
            3,
            Vec3::new(1.0, 2.0, 3.0),
            Vec3::new(0.0, 1.0, 0.0),
            false,
            &mut host,
        );
        assert_eq!(host.scratches.len(), 1);
        assert_eq!(host.scratches[0].0, ActorId(42));
        assert_eq!(host.scratches[0].1, FrameId(12));

        car.vehicle_repair(&mut host);
        assert_eq!(host.scratches_deleted, vec![ActorId(42)]);
        assert_eq!(host.fire_holes_cleared, vec![FrameId(77)]);

        car.wake_up();
        assert_eq!(car.act_state, ACTSTATE_ACTIVE);
    }

    // ------------------------------------------------------------------------
    // 17. C_car::Collision_Filter_Body
    // ------------------------------------------------------------------------

    #[test]
    fn test_collision_filter_body_crash_water_maslovka_irenka_and_signal() {
        let mut host = MockWorldHost {
            irenka_hit_wheel: true,
            ..MockWorldHost::default()
        };
        host.actor_types.insert(ActorId(7), ACTOR_PLAYER);
        host.human_energy.insert(ActorId(7), 90.0);

        let mut car = CarCore {
            speed: 10.0,
            velocity: Vec3::new(0.0, 0.0, 10.0),
            world_pos: Vec3::new(0.0, 1.0, 0.0),
            seat_count: 1,
            v_seats: vec![CarSeatInpoint {
                occupied: true,
                owner: Some(ActorId(7)),
                damage: 0.0,
            }],
            wheels: vec![CarWheel {
                contact_pos: Vec3::new(1.0, 0.0, 1.0),
                ground_velocity: Vec3::new(0.0, 0.0, 2.0),
                ..CarWheel::default()
            }],
            ..CarCore::default()
        };

        // 1) MAT_CRASH shatters when dynamic/nonface and speed > 0.1
        let crash = CollisionHeader {
            id: CollId(1),
            flags: COLLHF_NONFACE,
            material: MAT_CRASH as u8,
            frame: Some(FrameId(9)),
            ..CollisionHeader::default()
        };
        assert_eq!(
            car.collision_filter_body(&crash, Vec3::ZERO, Vec3::new(0.0, 1.0, 0.0), &mut host),
            None
        );
        assert_eq!(host.crash_models.len(), 1);
        assert_vec_approx(host.crash_models[0].1, Vec3::new(0.0, 0.0, -3.0), 1e-5);

        // 2) MAT_WATER_DEATH splashes, fails player, plays sound, and sets lethal occupant damage
        let water = CollisionHeader {
            id: CollId(2),
            material: MAT_WATER_DEATH as u8,
            ..CollisionHeader::default()
        };
        assert_eq!(
            car.collision_filter_body(&water, Vec3::new(5.0, 0.0, 0.0), Vec3::new(0.0, 1.0, 0.0), &mut host),
            None
        );
        assert!(car.in_water);
        assert!(host.game_failed);
        assert_eq!(host.wfall_count, 1);
        assert_eq!(host.particles.len(), 1);
        assert_eq!(host.particles[0].0, PARTICLE_WATER_SPLASH);
        assert_eq!(host.splash_sounds.len(), 1);
        assert_eq!(host.splash_sounds[0].1, SOUND_WATER_SPLASH);
        assert_approx(car.v_seats[0].damage, 91.0, 1e-5);

        // 3) MAT_MASLOVKA pushes car away when moving toward plane
        let maslovka = CollisionHeader {
            id: CollId(3),
            material: MAT_MASLOVKA as u8,
            ..CollisionHeader::default()
        };
        car.collided = true;
        assert_eq!(
            car.collision_filter_body(
                &maslovka,
                Vec3::new(0.0, 1.0, 1.0),
                Vec3::new(0.0, 0.0, -1.0),
                &mut host,
            ),
            None
        );
        assert!(car.maslovka_handled);
        assert_eq!(host.impulses.len(), 1);

        // 4) ACTOR_IRENKA spikes puncture wheel
        let spikes = CollisionHeader {
            id: CollId(4),
            flags: COLLHF_DYNAMIC,
            owner: Some(ActorId(88)),
            owner_type: Some(ACTOR_IRENKA),
            ..CollisionHeader::default()
        };
        assert_eq!(
            car.collision_filter_body(&spikes, Vec3::ZERO, Vec3::new(0.0, 1.0, 0.0), &mut host),
            None
        );
        assert_ne!(car.wheels[0].flags & WHEELF_PUNCTURED, 0);
        assert_eq!(host.tyre_breaks, vec![0]);

        // 5) COLLHF_CONTROL_SIGNAL destroyed at speed > 6.0
        let signal = CollisionHeader {
            id: CollId(5),
            flags: COLLHF_CONTROL_SIGNAL,
            ..CollisionHeader::default()
        };
        assert_eq!(
            car.collision_filter_body(
                &signal,
                Vec3::new(0.0, 0.0, 10.0),
                Vec3::new(0.0, 0.0, -1.0),
                &mut host,
            ),
            None
        );
        assert_eq!(host.destroyed_signals.len(), 1);
        assert_eq!(host.destroyed_signals[0].0, CollId(5));
        assert_eq!(host.destroyed_signals[0].4, Some(ActorId(7)));

        // 6) MAT_MASLOVKA with depth <= 0 and collided shifts car frame out of penetration
        car.maslovka_handled = false;
        car.collided = true;
        car.world_pos = Vec3::new(0.0, 1.0, 2.0);
        host.frame_local_pos.insert(car.frame, Vec3::new(0.0, 1.0, 2.0));
        assert_eq!(
            car.collision_filter_body(
                &maslovka,
                Vec3::new(0.0, 1.0, 1.0),
                Vec3::new(0.0, 0.0, -1.0),
                &mut host,
            ),
            None
        );
        assert_eq!(host.important_updates, 1);
        assert_vec_approx(
            host.get_frame_pos(car.frame),
            Vec3::new(0.0, 1.0, 1.0),
            1e-5,
        );

        // 7) MAT_DEATH marks in_water, fails player, and returns Some(id)
        let death = CollisionHeader {
            id: CollId(6),
            material: MAT_DEATH as u8,
            ..CollisionHeader::default()
        };
        car.in_water = false;
        assert_eq!(
            car.collision_filter_body(&death, Vec3::ZERO, Vec3::new(0.0, 1.0, 0.0), &mut host),
            Some(CollId(6))
        );
        assert!(car.in_water);
        assert_eq!(host.wfall_count, 2);

        // 8) Invisible car filters out dynamic actor collisions
        car.invisible = true;
        assert_eq!(
            car.collision_filter_body(&spikes, Vec3::ZERO, Vec3::new(0.0, 1.0, 0.0), &mut host),
            None
        );
    }

    // ------------------------------------------------------------------------
    // 18. C_car::Collision_Filter_Wheel
    // ------------------------------------------------------------------------

    #[test]
    fn test_collision_filter_wheel_water_maslovka_and_asphalt() {
        let mut car = CarCore {
            wheels: vec![CarWheel::default()],
            ..CarCore::default()
        };

        let water = CollisionHeader {
            id: CollId(1),
            material: MAT_WATER_DEATH as u8,
            ..CollisionHeader::default()
        };
        assert_eq!(car.collision_filter_wheel(&water, 0), None);
        assert_eq!(car.wheels[0].material, MAT_WATER_DEATH);

        let maslovka = CollisionHeader {
            id: CollId(2),
            material: MAT_MASLOVKA as u8,
            ..CollisionHeader::default()
        };
        assert_eq!(car.collision_filter_wheel(&maslovka, 0), None);

        let asphalt = CollisionHeader {
            id: CollId(3),
            material: 1,
            ..CollisionHeader::default()
        };
        assert_eq!(car.collision_filter_wheel(&asphalt, 0), Some(CollId(3)));
    }

    // ------------------------------------------------------------------------
    // 19–20. C_car_ex::SaveData & C_car_ex::DuplicateFrom
    // ------------------------------------------------------------------------

    #[test]
    fn test_car_ex_save_data_delegates_to_car_save_data() {
        let car_ex = CarExCore::new(CarCore {
            init_blob: vec![1, 2, 3, 4],
            ..CarCore::default()
        });
        assert_eq!(car_ex.subtype, ACTORSUB_CAR_EX);

        let mut chunk = MockChunkWriter::default();
        let mut host = MockSaveHost::default();
        assert!(car_ex.save_data(&mut chunk, &mut host));
        // Version (1) + compressed length (6) + compressed bytes ([0xCA, 0xFE, 1, 2, 3, 4])
        assert_eq!(
            chunk.bytes,
            vec![1, 0, 0, 0, 6, 0, 0, 0, 0xCA, 0xFE, 1, 2, 3, 4]
        );

        let mut failing_host = MockSaveHost {
            fail: true,
            ..MockSaveHost::default()
        };
        let mut chunk2 = MockChunkWriter::default();
        assert!(!car_ex.save_data(&mut chunk2, &mut failing_host));
        assert!(chunk2.bytes.is_empty());
    }

    #[test]
    fn test_car_ex_duplicate_from_delegates_to_car_duplicate_from() {
        let mut car_ex = CarExCore::new(CarCore {
            actor_id: ActorId(20),
            ..CarCore::default()
        });
        let mut host = MockDuplicateHost::default();

        // Non-car source is ignored
        let non_car = CarDuplicateSource {
            actor_id: ActorId(5),
            actor_type: ACTOR_DOOR,
            init_blob: vec![9, 9],
        };
        car_ex.duplicate_from(&non_car, &mut host);
        assert!(host.base_dups.is_empty());
        assert!(host.init_cars.is_empty());

        // ACTOR_CAR source duplicates base actor and calls InitCar(&init, 0)
        let car_src = CarDuplicateSource {
            actor_id: ActorId(6),
            actor_type: ACTOR_CAR,
            init_blob: vec![7, 8, 9],
        };
        car_ex.duplicate_from(&car_src, &mut host);
        assert_eq!(host.base_dups, vec![(ActorId(20), ActorId(6))]);
        assert_eq!(host.init_cars, vec![(ActorId(20), vec![7, 8, 9], 0)]);
        assert_eq!(car_ex.car.init_blob, vec![7, 8, 9]);
    }
}
