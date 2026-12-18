#![forbid(unsafe_code)]
//! `C_game` Part B (World, Box Placements, Save/Load, Lighting, Sound Pause,
//! Scratches, Dead Humans, Hydrants, Inter-City Collisions, Road Blocks).
//!
//! Ported directly from `mafia-re/game/mission/game.cpp` and `game.h` into
//! self-contained safe Rust (std-only).
//!
//! Covers 27 `Game.exe` functions (image base `0x00400000`):
//! - `0x005b3b10` (`0x1b3b10`): `C_game::BoxPlacement_RestoreInfo`
//! - `0x005b3c00` (`0x1b3c00`): `C_game::BoxPlacement_GetStartPoint`
//! - `0x005b3c80` (`0x1b3c80`): `C_game::BoxPlacementGetNextDest`
//! - `0x005b4010` (`0x1b4010`): `C_game::BoxPlacementGetEnemyDest`
//! - `0x005b4190` (`0x1b4190`): `C_game::BoxPlacement_GetBox`
//! - `0x005b41d0` (`0x1b41d0`): `C_game::BoxPlacement_GetBoxDest`
//! - `0x005b4210` (`0x1b4210`): `C_game::BoxPlacement_MoveBoxToDest`
//! - `0x005b42e0` (`0x1b42e0`): `C_game::BoxRecompileBoxForCar`
//! - `0x005b44e0` (`0x1b44e0`): `C_game::BoxPlacementPoPiciNaZkurvenemAute`
//! - `0x005b47d0` (`0x1b47d0`): `C_game::SaveGameGetSize`
//! - `0x005b4920` (`0x1b4920`): `C_game::SaveGameSave`
//! - `0x005b4d10` (`0x1b4d10`): `C_game::SaveGameLoad`
//! - `0x005b5410` (`0x1b5410`): `C_game::SaveGameLoadBefore`
//! - `0x005b5ad0` (`0x1b5ad0`): `C_game::S_hlp::cbLightness`
//! - `0x005b5b40` (`0x1b5b40`): `C_game::AddShootLight`
//! - `0x005b8430` (`0x1b8430`): `C_game::PauseAllSounds`
//! - `0x005b8540` (`0x1b8540`): `C_game::S_hlp::cbPauseSounds`
//! - `0x005b85f0` (`0x1b85f0`): `C_game::PlayAllSounds`
//! - `0x005b8780` (`0x1b8780`): `C_game::ScratchAdd`
//! - `0x005b8bb0` (`0x1b8bb0`): `C_game::ScratchRecompile`
//! - `0x005b8c20` (`0x1b8c20`): `C_game::ScratchDeleteFromCar`
//! - `0x005b8c60` (`0x1b8c60`): `C_game::ScratchGetFreeIdx`
//! - `0x005b9850` (`0x1b9850`): `C_game::DelDeadHumanForTick`
//! - `0x005b9b90` (`0x1b9b90`): `C_game::AddHydrant`
//! - `0x005bab80` (`0x1bab80`): `C_game::InterCity_GameInit`
//! - `0x005bca20` (`0x1bca20`): `C_game::S_RoadBlock::operator=`
//! - `0x005bcbc0` (`0x1bcbc0`): `C_game::S_RoadBlock::`scalar deleting destructor'`

use std::collections::{BTreeMap, HashSet};
use std::f32::consts::PI;

// ============================================================================
// Constants matching mafia-re headers
// ============================================================================

/// Epsilon matching LS3DF `MRG_ZERO`.
pub const MRG_ZERO: f32 = 1e-8;
/// Quaternion scalar unity threshold (`1.0 - MRG_ZERO`).
pub const QUAT_ONE_LIMIT: f32 = 1.0 - MRG_ZERO;

/// `S_box_placement::id` sentinel for a box with no destination (`game.h:351`).
pub const BOXID_NONE: i32 = 121212;

/// `S_game_savegame::version` (`game.h:175`).
pub const GAME_SAVEGAME_VERSION: u8 = 10;
/// Packed size of `S_game_savegame` (`0x43` = 67 bytes, `game.h:135`).
pub const GAME_SAVEGAME_HEADER_SIZE: usize = 0x43;
/// Packed size of `S_i_show_savegame` (`0x19` = 25 bytes, `game.h:161`).
pub const ISHOW_SAVEGAME_SIZE: usize = 0x19;
/// Size of `S_i_show_fade` (`0x10` = 16 bytes, `game.h:300`).
pub const ISHOW_FADE_SIZE: usize = 0x10;
/// Size of `S_GameItem` (`0x10` = 16 bytes, `g_inventory.h:12`).
pub const GAME_ITEM_SIZE: usize = 0x10;
/// Number of `S_GameItem` slots in `S_inventory_save` (1+1+5+1+4 = 12).
pub const INVENTORY_SAVE_SLOTS: usize = 12;
/// Serialized size of one `G_Inventory`: 4-byte flags + 12 * 16 bytes (`0xc4` = 196).
pub const INVENTORY_SAVE_SIZE: usize = 4 + INVENTORY_SAVE_SLOTS * GAME_ITEM_SIZE;
/// Serialized size of one `S_using_object_savegame` (`0x30` = 48 bytes, `tools.h:99`).
pub const USING_OBJECT_SAVEGAME_SIZE: usize = 0x30;
/// Version tag for the embedded chase (`C_sledovacka`) save record.
pub const SLEDOVACKA_SAVEGAME_VERSION: u8 = 1;

/// Safety cap for deserialized collection counts.
pub const MAX_DESERIALIZED_COUNT: usize = 65_536;
/// Safety cap for deserialized video/music stream name lengths.
pub const MAX_SHOW_NAME_LEN: usize = 4096;
/// Safety cap for recursive frame-tree walks (guards against cyclic graphs).
pub const MAX_TREE_DEPTH: usize = 256;

/// `C_game::i_shows` flag: loop at end (`game.h:288`).
pub const ISHOWF_LOOP: u32 = 0x1;
/// `C_game::i_shows` flag: city music, excluded from savegames (`game.h:290`).
pub const ISHOWF_CITY_MUSIC: u32 = 0x2;

/// `G_IndicatorsClass::show_flags`: HUD clock timer visible (`g_indicators.h:38`).
pub const INDF_TIMER: u32 = 0x8;
/// `G_IndicatorsClass::BonusSetCount` value that hides the bonus counter (`g_indicators.h:26`).
pub const BONUS_NONE: i32 = 0x7fff_ffff;

/// `C_game::shoot_lights` pool size (`game.h:551`).
pub const NUM_SHOOT_LIGHTS: usize = 10;
/// `C_game::scratches` pool size (`game.h:654`).
pub const MAX_SCRATCHES: usize = 100;
/// `C_game::track_textures` count (`game.h:538`).
pub const NUM_TRACK_TEXTURES: usize = 10;
/// `C_game::track_textures` index for car scratches (`skrob.tga`, `game.h:133`).
pub const TRACK_TEXTURE_SCRATCH: usize = 9;

/// `S_hydrant` particle ID (`game.h:243`).
pub const PARTICLE_HYDRANT: i32 = 0x57;
/// `S_hydrant` sound table ID (`game.h:244`).
pub const SOUND_HYDRANT: u32 = 0x147;
/// `S_mission_options::particles` High setting (`settings.h:24`).
pub const OPTION_LOW: i32 = 0;
pub const OPTION_MEDIUM: i32 = 1;
pub const OPTION_HIGH: i32 = 2;

/// `I3D_frame::LinkTo` flag: preserve world matrix (`I3d_common.h:315`).
pub const I3DLINK_UPDMATRIX: u32 = 0x1;
/// `I3D_projector::MakeProjection` flag: target frame only (`I3d_projector.h:25`).
pub const PROJF_NO_CHILDREN: u32 = 0x10;

/// Dynamic collision shape: oriented bounding box (`g_colls.h:52`).
pub const DYNCOLL_OBB: u32 = 0x40;
/// Dynamic collision flag: carryable box (`g_colls.h:96`).
pub const DYNCOLLF_BOX: u32 = 0x1000;
/// Dynamic collision flag: trigger / inter-city invisible barrier (`g_colls.h:98`).
pub const DYNCOLLF_TRIGGER: u32 = 0x4000;

/// `C_using_object` flags (`tools.h:44-45`).
pub const USINGF_DELETE: u32 = 0x1;
pub const USINGF_FRAME: u32 = 0x2;
/// Special action item ID (`g_material.h:174`).
pub const GAMEITEM_SPECIAL_ACTION: u16 = 1;
/// Special action sub-IDs (`tools.h:59-60`).
pub const USING_ACTION_PICK_UP_BOX: i32 = 2010;
pub const USING_ACTION_DROP_BOX: i32 = 2011;

/// Vehicle deformation zone types (`C_Vehicle.h:784-792`).
pub const DEFZONE_BODY: u32 = 1;
pub const DEFZONE_BUMPER: u32 = 2;
pub const DEFZONE_GLASS: u32 = 3;
pub const DEFZONE_MIRROR: u32 = 4;
pub const DEFZONE_LIGHT: u32 = 5;
pub const DEFZONE_WING: u32 = 6;
pub const DEFZONE_SPZ: u32 = 7;
pub const DEFZONE_DOOR: u32 = 8;
pub const DEFZONE_ROOF: u32 = 9;

// ============================================================================
// Identifiers & Math Primitives (matching LS3DF row-vector conventions)
// ============================================================================

/// Unique identifier for a scene frame (`I3D_frame *`).
pub type FrameId = u32;
/// Unique identifier for an actor (`C_actor *`, `C_car *`, `C_human *`).
pub type ActorId = u32;
/// Unique identifier for a texture (`ITexture *`).
pub type TextureId = u32;

#[inline]
fn sanitize_f32(v: f32, fallback: f32) -> f32 {
    if v.is_finite() {
        v
    } else {
        fallback
    }
}

/// 3D vector (`S_vector`, `I3d_math.h:66`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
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
    pub const UNIT_Z: Self = Self {
        x: 0.0,
        y: 0.0,
        z: 1.0,
    };

    pub const fn new(x: f32, y: f32, z: f32) -> Self {
        Self { x, y, z }
    }

    pub fn sanitized(self) -> Self {
        Self {
            x: sanitize_f32(self.x, 0.0),
            y: sanitize_f32(self.y, 0.0),
            z: sanitize_f32(self.z, 0.0),
        }
    }

    pub fn add_vec(self, other: Self) -> Self {
        Self::new(self.x + other.x, self.y + other.y, self.z + other.z)
    }

    pub fn sub_vec(self, other: Self) -> Self {
        Self::new(self.x - other.x, self.y - other.y, self.z - other.z)
    }

    pub fn mul_comp(self, other: Self) -> Self {
        Self::new(self.x * other.x, self.y * other.y, self.z * other.z)
    }

    pub fn scale(self, s: f32) -> Self {
        Self::new(self.x * s, self.y * s, self.z * s)
    }

    pub fn dot(self, other: Self) -> f32 {
        self.x * other.x + self.y * other.y + self.z * other.z
    }

    pub fn cross(self, other: Self) -> Self {
        Self::new(
            self.y * other.z - self.z * other.y,
            self.z * other.x - self.x * other.z,
            self.x * other.y - self.y * other.x,
        )
    }

    pub fn square(self) -> f32 {
        self.x * self.x + self.y * self.y + self.z * self.z
    }

    /// `S_vector::Magnitude` (`I3d_math.h:220`).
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

    /// `S_vector::SetNormalized` (`I3d_math.h:265`).
    pub fn normalized(self) -> Self {
        let v = self.sanitized();
        let sq = v.square();
        if (sq - 1.0).abs() < MRG_ZERO {
            return v;
        }
        if sq < MRG_ZERO {
            if v.x != 0.0 {
                return Self::new(if v.x < 0.0 { -1.0 } else { 1.0 }, 0.0, 0.0);
            } else if v.z != 0.0 {
                return Self::new(0.0, 0.0, if v.z < 0.0 { -1.0 } else { 1.0 });
            } else {
                return Self::new(0.0, if v.y < 0.0 { -1.0 } else { 1.0 }, 0.0);
            }
        }
        let inv = 1.0 / sq.sqrt();
        v.scale(inv)
    }

    /// Row-vector affine transform `self * m` (`I3d_math.cpp:813`).
    pub fn transform(self, m: &Mat4) -> Self {
        Self::new(
            self.x * m.m[0][0] + self.y * m.m[1][0] + self.z * m.m[2][0] + m.m[3][0],
            self.x * m.m[0][1] + self.y * m.m[1][1] + self.z * m.m[2][1] + m.m[3][1],
            self.x * m.m[0][2] + self.y * m.m[1][2] + self.z * m.m[2][2] + m.m[3][2],
        )
    }
}

/// Rotation quaternion (`S_quat`, `I3d_math.h:413`): scalar `s` first, then axis `v`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Quat {
    pub s: f32,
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
        s: 1.0,
        x: 0.0,
        y: 0.0,
        z: 0.0,
    };

    pub const fn new(s: f32, x: f32, y: f32, z: f32) -> Self {
        Self { s, x, y, z }
    }

    pub fn normalized(self) -> Self {
        let s = sanitize_f32(self.s, 1.0);
        let x = sanitize_f32(self.x, 0.0);
        let y = sanitize_f32(self.y, 0.0);
        let z = sanitize_f32(self.z, 0.0);
        let sq = s * s + x * x + y * y + z * z;
        if sq > MRG_ZERO && sq.is_finite() {
            if (sq - 1.0).abs() < MRG_ZERO {
                return Self::new(s, x, y, z);
            }
            let inv = 1.0 / sq.sqrt();
            return Self::new(s * inv, x * inv, y * inv, z * inv);
        }
        Self::IDENTITY
    }

    /// `S_quat::Make(axis, angle)` (`I3d_math.cpp:1020`).
    pub fn from_axis_angle(axis: Vec3, angle: f32) -> Self {
        let axis = axis.sanitized();
        let half = sanitize_f32(angle, 0.0) * 0.5;
        let s = half.cos();
        let sin_h = half.sin();
        let v = axis.scale(sin_h);
        let sq = v.x * v.x + v.y * v.y + v.z * v.z + s * s;
        if !sq.is_finite() || sq < MRG_ZERO {
            return Self::IDENTITY;
        }
        if (sq - 1.0).abs() < MRG_ZERO {
            return Self::new(s, v.x, v.y, v.z);
        }
        let inv = 1.0 / sq.sqrt();
        Self::new(s * inv, v.x * inv, v.y * inv, v.z * inv)
    }

    /// `S_quat::RotationMatrix` (`I3d_math.cpp:960`).
    pub fn rotation_matrix(self) -> Mat4 {
        let s = sanitize_f32(self.s, 1.0);
        if s.abs() >= 1.0 {
            return Mat4::IDENTITY;
        }
        let x = sanitize_f32(self.x, 0.0);
        let y = sanitize_f32(self.y, 0.0);
        let z = sanitize_f32(self.z, 0.0);
        let x2 = x + x;
        let y2 = y + y;
        let z2 = z + z;
        let xx = x * x2;
        let xy = x * y2;
        let xz = x * z2;
        let yy = y * y2;
        let yz = y * z2;
        let zz = z * z2;
        let wx = s * x2;
        let wy = s * y2;
        let wz = s * z2;
        Mat4 {
            m: [
                [1.0 - (yy + zz), xy - wz, xz + wy, 0.0],
                [xy + wz, 1.0 - (xx + zz), yz - wx, 0.0],
                [xz - wy, yz + wx, 1.0 - (xx + yy), 0.0],
                [0.0, 0.0, 0.0, 1.0],
            ],
        }
    }

    /// Extract unit quaternion from the orthonormalized upper 3x3 of `m`.
    pub fn from_matrix(m: &Mat4) -> Self {
        let scale = m.get_scale();
        if !scale.x.is_finite()
            || !scale.y.is_finite()
            || !scale.z.is_finite()
            || scale.x < MRG_ZERO
            || scale.y < MRG_ZERO
            || scale.z < MRG_ZERO
        {
            return Self::IDENTITY;
        }
        let r00 = m.m[0][0] / scale.x;
        let r01 = m.m[0][1] / scale.x;
        let r02 = m.m[0][2] / scale.x;
        let r10 = m.m[1][0] / scale.y;
        let r11 = m.m[1][1] / scale.y;
        let r12 = m.m[1][2] / scale.y;
        let r20 = m.m[2][0] / scale.z;
        let r21 = m.m[2][1] / scale.z;
        let r22 = m.m[2][2] / scale.z;
        // Note: Bobic / LS3DF matrix has m[0][1]=xy-wz, m[1][0]=xy+wz (transpose of RH).
        let trace = r00 + r11 + r22;
        let q = if trace > 0.0 {
            let s = (trace + 1.0).sqrt() * 2.0;
            Self::new(0.25 * s, (r21 - r12) / s, (r02 - r20) / s, (r10 - r01) / s)
        } else if r00 > r11 && r00 > r22 {
            let s = (1.0 + r00 - r11 - r22).max(MRG_ZERO).sqrt() * 2.0;
            Self::new((r21 - r12) / s, 0.25 * s, (r01 + r10) / s, (r02 + r20) / s)
        } else if r11 > r22 {
            let s = (1.0 + r11 - r00 - r22).max(MRG_ZERO).sqrt() * 2.0;
            Self::new((r02 - r20) / s, (r01 + r10) / s, 0.25 * s, (r12 + r21) / s)
        } else {
            let s = (1.0 + r22 - r00 - r11).max(MRG_ZERO).sqrt() * 2.0;
            Self::new((r10 - r01) / s, (r02 + r20) / s, (r12 + r21) / s, 0.25 * s)
        };
        q.normalized()
    }
}

/// 4x4 row-major affine matrix (`S_matrix`, `I3d_math.h:352`).
#[derive(Clone, Copy, Debug, PartialEq)]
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
        Vec3::new(self.m[r][0], self.m[r][1], self.m[r][2])
    }

    pub fn set_row(&mut self, r: usize, v: Vec3) {
        self.m[r][0] = v.x;
        self.m[r][1] = v.y;
        self.m[r][2] = v.z;
    }

    pub fn translation(&self) -> Vec3 {
        self.row(3)
    }

    pub fn get_scale(&self) -> Vec3 {
        Vec3::new(
            self.row(0).magnitude(),
            self.row(1).magnitude(),
            self.row(2).magnitude(),
        )
    }

    /// `S_matrix::Make` (`I3d_math.cpp:254`): affine product `self * other`.
    pub fn mul_affine(&self, other: &Self) -> Self {
        let mut r = Self::IDENTITY;
        for row in 0..3 {
            for col in 0..3 {
                r.m[row][col] = self.m[row][0] * other.m[0][col]
                    + self.m[row][1] * other.m[1][col]
                    + self.m[row][2] * other.m[2][col];
            }
            r.m[row][3] = 0.0;
        }
        for col in 0..3 {
            r.m[3][col] = self.m[3][0] * other.m[0][col]
                + self.m[3][1] * other.m[1][col]
                + self.m[3][2] * other.m[2][col]
                + other.m[3][col];
        }
        r.m[3][3] = 1.0;
        r
    }

    /// `S_matrix::Inverse` (`I3d_math.cpp:221`): affine inverse; singular yields identity + `false`.
    pub fn inverse(&self) -> (Self, bool) {
        let a = &self.m;
        let c00 = a[1][1] * a[2][2] - a[2][1] * a[1][2];
        let c10 = a[2][2] * a[1][0] - a[2][0] * a[1][2];
        let c20 = a[2][1] * a[1][0] - a[1][1] * a[2][0];
        let det = a[0][0] * c00 - c10 * a[0][1] + c20 * a[0][2];
        if !det.is_finite() || det.abs() < MRG_ZERO {
            return (Self::IDENTITY, false);
        }
        let inv_det = 1.0 / det;
        let mut out = Self::IDENTITY;
        out.m[0][0] = inv_det * c00;
        out.m[0][1] = -(a[2][2] * a[0][1] - a[2][1] * a[0][2]) * inv_det;
        out.m[0][2] = (a[1][2] * a[0][1] - a[0][2] * a[1][1]) * inv_det;
        out.m[0][3] = 0.0;
        out.m[1][0] = -inv_det * c10;
        out.m[1][1] = (a[0][0] * a[2][2] - a[0][2] * a[2][0]) * inv_det;
        out.m[1][2] = -(a[0][0] * a[1][2] - a[0][2] * a[1][0]) * inv_det;
        out.m[1][3] = 0.0;
        out.m[2][0] = inv_det * c20;
        out.m[2][1] = -(a[2][1] * a[0][0] - a[2][0] * a[0][1]) * inv_det;
        out.m[2][2] = (a[1][1] * a[0][0] - a[1][0] * a[0][1]) * inv_det;
        out.m[2][3] = 0.0;
        out.m[3][0] = -(a[3][0] * out.m[0][0] + a[3][1] * out.m[1][0] + a[3][2] * out.m[2][0]);
        out.m[3][1] = -(a[3][0] * out.m[0][1] + a[3][1] * out.m[1][1] + a[3][2] * out.m[2][1]);
        out.m[3][2] = -(a[3][0] * out.m[0][2] + a[3][1] * out.m[1][2] + a[3][2] * out.m[2][2]);
        out.m[3][3] = 1.0;
        (out, true)
    }

    /// `RotateZMatrix` (`I3d_math.cpp:62`).
    pub fn rotate_z(angle: f32) -> Self {
        let mut r = Self::IDENTITY;
        let c = sanitize_f32(angle, 0.0).cos();
        let s = sanitize_f32(angle, 0.0).sin();
        r.m[0][0] = c;
        r.m[0][1] = s;
        r.m[1][0] = -s;
        r.m[1][1] = c;
        r
    }

    /// `S_matrix::SetDir(dir)` (`I3d_math.cpp:631`) with optional roll around Z.
    pub fn from_dir_roll(dir: Vec3, roll: f32) -> Self {
        let dir = dir.sanitized();
        let mut m = Self::IDENTITY;
        m.set_row(2, dir.normalized());
        let sq = dir.z * dir.z + dir.x * dir.x;
        if sq > MRG_ZERO {
            if (sq - 1.0).abs() < MRG_ZERO {
                m.m[0][0] = dir.z;
                m.m[0][2] = -dir.x;
            } else {
                let f = 1.0 / sq.sqrt();
                m.m[0][0] = dir.z * f;
                m.m[0][2] = -(dir.x * f);
            }
        }
        if dir.z.abs() + dir.x.abs() > MRG_ZERO {
            m.set_row(0, Vec3::new(dir.z, 0.0, -dir.x).normalized());
        }
        let y_axis = m.row(0).cross(dir).scale(-1.0).normalized();
        m.set_row(1, y_axis);
        let roll = sanitize_f32(roll, 0.0);
        if roll.abs() > MRG_ZERO {
            Self::rotate_z(roll).mul_affine(&m)
        } else {
            m
        }
    }

    /// `S_matrix::SetDir3(dir, up)` (`I3d_math.cpp:654`).
    pub fn from_dir_up(dir: Vec3, up: Vec3) -> Self {
        let dir = dir.sanitized();
        let up = up.sanitized();
        let z = dir.normalized();
        let mut u = up.sub_vec(z.scale(up.dot(z)));
        if u.dot(u) < MRG_ZERO {
            u = Vec3::new(0.0, 0.0, 1.0).sub_vec(z.scale(z.z));
            if u.dot(u) < MRG_ZERO {
                u = Vec3::new(0.0, 1.0, 0.0).sub_vec(z.scale(z.y));
                if u.dot(u) < MRG_ZERO {
                    u = Vec3::new(0.0, 1.0, 0.0);
                }
            }
        }
        let y = u.normalized();
        let x = u.cross(dir).normalized();
        let mut m = Self::IDENTITY;
        m.set_row(0, x);
        m.set_row(1, y);
        m.set_row(2, z);
        m
    }
}

/// Axis-aligned bounding box (`I3D_bbox`, `I3d_math.h:504`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BBox {
    pub min: Vec3,
    pub max: Vec3,
}

impl Default for BBox {
    fn default() -> Self {
        Self {
            min: Vec3::new(-0.5, -0.5, -0.5),
            max: Vec3::new(0.5, 0.5, 0.5),
        }
    }
}

/// Bounding sphere (`I3D_bsphere`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BSphere {
    pub pos: Vec3,
    pub radius: f32,
}

impl Default for BSphere {
    fn default() -> Self {
        Self {
            pos: Vec3::ZERO,
            radius: 0.5,
        }
    }
}

/// Combined bounding volume (`I3D_bvolume`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct BVolume {
    pub bbox: BBox,
    pub bsphere: BSphere,
}

// ============================================================================
// Scene Graph, Actors, Sounds, Projectors, Lights, Collisions
// ============================================================================

/// `I3D_FRAME_TYPE` (`I3d_common.h:66`).
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum FrameType {
    #[default]
    Null,
    Visual,
    Light,
    Camera,
    Sound,
    Sector,
    Dummy,
    Model,
    Other,
}

/// `I3D_VISUAL_TYPE` (`I3d_common.h:89`).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum VisualType {
    Object,
    LitObject,
    Billboard,
    SingleMesh,
    LensFlare,
    Morph,
    SingleMorph,
    Projector,
    PartBase,
    PartElement,
    LandPatch,
    Mirror,
    Shadow,
}

/// `SHADOW_MODE` (`I3d_visual.h:21`).
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum ShadowMode {
    Mode0,
    #[default]
    Mode1,
    Mode2,
}

/// `PROJECTOR_MODE` (`I3d_projector.h:12`).
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum ProjectorMode {
    #[default]
    Add,
    Blend,
    AddFade,
    BlendFade,
}

/// `C_actor::type` subset relevant to `C_game` Part B (`C_actor.h:18`).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ActorType {
    Player,
    Human,
    Car,
    Entity,
    Other,
}

/// Sound state on a `FrameType::Sound` frame (`I3D_sound`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SoundFrameState {
    pub sound_table_id: Option<u32>,
    pub is_playing: bool,
    pub curr_time: u32,
    pub volume: f32,
    pub volume_out: f32,
    pub loop_flag: bool,
    pub force_update_count: u32,
}

/// Light state on a `FrameType::Light` frame (`I3D_light`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LightFrameState {
    pub near_range: f32,
    pub far_range: f32,
    pub diffuse_power: f32,
}

/// Projector state on a scratch projector frame (`I3D_projector`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ProjectorFrameState {
    pub mode: ProjectorMode,
    pub orthogonal: bool,
    pub texture: Option<TextureId>,
    pub alpha: f32,
    pub color: Vec3,
    pub num_faces: i32,
    pub num_faces_t: i32,
    pub last_projection_flags: u32,
    pub last_projection_target: Option<FrameId>,
    pub projection_count: u32,
}

/// Car metadata attached to a car's root frame (`C_car`).
#[derive(Clone, Debug, PartialEq)]
pub struct CarState {
    pub actor_id: ActorId,
    pub frame: FrameId,
    pub special_dynamic_colls: bool,
    pub vehicle_pos: Vec3,
    pub velocity: Vec3,
    pub mass: f32,
}

impl Default for CarState {
    fn default() -> Self {
        Self {
            actor_id: 0,
            frame: 0,
            special_dynamic_colls: false,
            vehicle_pos: Vec3::ZERO,
            velocity: Vec3::ZERO,
            mass: 1000.0,
        }
    }
}

/// Scene node (`I3D_frame`).
#[derive(Clone, Debug, PartialEq)]
pub struct SceneFrame {
    pub id: FrameId,
    pub frame_type: FrameType,
    pub visual_type: Option<VisualType>,
    pub parent: Option<FrameId>,
    pub children: Vec<FrameId>,
    pub local_pos: Vec3,
    pub local_dir: Vec3,
    pub local_rot: Quat,
    pub local_scale: Vec3,
    pub local_matrix: Mat4,
    pub world_matrix: Mat4,
    pub on: bool,
    pub lightness: f32,
    pub projector_mode: ShadowMode,
    pub hr_bound_volume: BVolume,
    pub dummy_bbox: BBox,
    /// Number of opaque/transparent faces available when a projector clips onto this frame.
    pub receiver_faces: i32,
    pub receiver_faces_t: i32,
    pub actor: Option<ActorId>,
    pub actor_type: Option<ActorType>,
    pub sound: Option<SoundFrameState>,
    pub light: Option<LightFrameState>,
    pub projector: Option<ProjectorFrameState>,
    pub sector_lights: Vec<FrameId>,
    pub update_count: u32,
}

impl SceneFrame {
    pub fn new(id: FrameId, frame_type: FrameType) -> Self {
        Self {
            id,
            frame_type,
            visual_type: if frame_type == FrameType::Visual {
                Some(VisualType::Object)
            } else {
                None
            },
            parent: None,
            children: Vec::new(),
            local_pos: Vec3::ZERO,
            local_dir: Vec3::UNIT_Z,
            local_rot: Quat::IDENTITY,
            local_scale: Vec3::ONE,
            local_matrix: Mat4::IDENTITY,
            world_matrix: Mat4::IDENTITY,
            on: true,
            lightness: 1.0,
            projector_mode: ShadowMode::Mode1,
            hr_bound_volume: BVolume::default(),
            dummy_bbox: BBox::default(),
            receiver_faces: 4,
            receiver_faces_t: 0,
            actor: None,
            actor_type: None,
            sound: if frame_type == FrameType::Sound {
                Some(SoundFrameState::default())
            } else {
                None
            },
            light: if frame_type == FrameType::Light {
                Some(LightFrameState::default())
            } else {
                None
            },
            projector: None,
            sector_lights: Vec::new(),
            update_count: 0,
        }
    }

    pub fn world_pos(&self) -> Vec3 {
        self.world_matrix.translation()
    }

    pub fn world_scale(&self) -> Vec3 {
        if self.parent.is_none() {
            self.local_scale
        } else {
            self.world_matrix.get_scale()
        }
    }

    pub fn world_rot(&self) -> Quat {
        Quat::from_matrix(&self.world_matrix)
    }

    fn rebuild_local_matrix(&mut self) {
        let mut m = self.local_rot.rotation_matrix();
        m.set_row(0, m.row(0).scale(self.local_scale.x));
        m.set_row(1, m.row(1).scale(self.local_scale.y));
        m.set_row(2, m.row(2).scale(self.local_scale.z));
        m.set_row(3, self.local_pos);
        self.local_matrix = m;
    }
}

/// Moving collision volume (`tDynamicCollObject`, `g_colls.h:110`).
#[derive(Clone, Debug, PartialEq)]
pub struct DynamicCollObject {
    pub coll_id: u32,
    pub coll_type: u32,
    pub frame: Option<FrameId>,
    pub flags: u32,
    pub bsphere: BSphere,
    pub bbox: BBox,
    pub matrix: Mat4,
    pub inv_matrix: Mat4,
    pub owner: Option<ActorId>,
    pub inserted: bool,
}

impl Default for DynamicCollObject {
    fn default() -> Self {
        Self {
            coll_id: 0,
            coll_type: DYNCOLL_OBB,
            frame: None,
            flags: 0,
            bsphere: BSphere::default(),
            bbox: BBox::default(),
            matrix: Mat4::IDENTITY,
            inv_matrix: Mat4::IDENTITY,
            owner: None,
            inserted: false,
        }
    }
}

// ============================================================================
// Box Placement & Using Object Types
// ============================================================================

/// Saved pre-pickup box transform (`C_game::S_box_placement_temp`, `game.h:189`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BoxPlacementTemp {
    pub frame: FrameId,
    pub parent: Option<FrameId>,
    pub pos: Vec3,
    pub dir: Vec3,
}

/// Frame placement record restored at mission end (`C_game::S_frame_placement`, `game.h:363`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FramePlacement {
    pub frame: FrameId,
    pub pos: Vec3,
    pub rot: Quat,
    pub scale: Vec3,
    pub parent: Option<FrameId>,
    pub on: bool,
}

/// Item carried or placed (`S_GameItem`, `g_inventory.h:12`).
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct GameItem {
    pub id: u16,
    pub clip_out: u16,
    pub ammo_loaded: i32,
    pub ammo_spare: i32,
    pub using_object_tag: u32,
}

impl GameItem {
    pub fn write_le(&self, out: &mut Vec<u8>) {
        out.extend_from_slice(&self.id.to_le_bytes());
        out.extend_from_slice(&self.clip_out.to_le_bytes());
        out.extend_from_slice(&self.ammo_loaded.to_le_bytes());
        out.extend_from_slice(&self.ammo_spare.to_le_bytes());
        out.extend_from_slice(&self.using_object_tag.to_le_bytes());
    }

    pub fn read_le(data: &[u8], cursor: &mut usize) -> Option<Self> {
        let end = cursor.checked_add(GAME_ITEM_SIZE)?;
        let slice = data.get(*cursor..end)?;
        *cursor = end;
        Some(Self {
            id: u16::from_le_bytes([slice[0], slice[1]]),
            clip_out: u16::from_le_bytes([slice[2], slice[3]]),
            ammo_loaded: i32::from_le_bytes([slice[4], slice[5], slice[6], slice[7]]),
            ammo_spare: i32::from_le_bytes([slice[8], slice[9], slice[10], slice[11]]),
            using_object_tag: u32::from_le_bytes([slice[12], slice[13], slice[14], slice[15]]),
        })
    }
}

/// Interactable object (`C_using_object::S_using_object`, `tools.h:77`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct UsingObject {
    pub id: u32,
    pub pos: Vec3,
    pub radius_sq: f32,
    pub flags: u32,
    pub frame: Option<FrameId>,
    pub actor: Option<ActorId>,
    pub sector: Option<FrameId>,
    pub scripted: bool,
    pub item: GameItem,
}

/// Serialized put-down weapon (`C_using_object::S_using_object_savegame`, `tools.h:99`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct UsingObjectSaveRecord {
    pub item: GameItem,
    pub pos: Vec3,
    pub rot: Quat,
    pub radius_sq: f32,
}

impl UsingObjectSaveRecord {
    pub fn write_le(&self, out: &mut Vec<u8>) {
        self.item.write_le(out);
        write_vec3_le(out, self.pos);
        write_quat_le(out, self.rot);
        out.extend_from_slice(&sanitize_f32(self.radius_sq, 0.5).to_le_bytes());
    }

    pub fn read_le(data: &[u8], cursor: &mut usize) -> Option<Self> {
        let item = GameItem::read_le(data, cursor)?;
        let pos = read_vec3_le(data, cursor)?;
        let rot = read_quat_le(data, cursor)?;
        let radius_sq = read_f32_le(data, cursor)?;
        Some(Self {
            item,
            pos,
            rot,
            radius_sq: sanitize_f32(radius_sq, 0.5),
        })
    }
}

/// Active using-object manager (`C_using_object`, `tools.h:70`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct UsingObjectManager {
    pub objects: Vec<UsingObject>,
    pub saved_weapons: Vec<UsingObjectSaveRecord>,
    pub next_id: u32,
}

impl UsingObjectManager {
    pub fn add_or_update(&mut self, obj: UsingObject) {
        for existing in &mut self.objects {
            if existing.id == obj.id {
                *existing = obj;
                return;
            }
        }
        self.objects.push(obj);
    }

    pub fn del_by_id(&mut self, id: u32) {
        for i in (0..self.objects.len()).rev() {
            if self.objects[i].id == id {
                self.objects.swap_remove(i);
                return;
            }
        }
    }

    pub fn contains(&self, id: u32) -> bool {
        self.objects.iter().any(|o| o.id == id)
    }

    pub fn save_game_get_size(&self) -> u32 {
        let weapon_count = self
            .objects
            .iter()
            .filter(|o| {
                !o.scripted
                    && o.item.id > GAMEITEM_SPECIAL_ACTION
                    && o.flags == (USINGF_DELETE | USINGF_FRAME)
            })
            .count()
            .saturating_add(self.saved_weapons.len());
        let bytes = 4usize.saturating_add(weapon_count.saturating_mul(USING_OBJECT_SAVEGAME_SIZE));
        u32::try_from(bytes).unwrap_or(u32::MAX)
    }

    pub fn save_game_save(&self, out: &mut Vec<u8>, frames: &BTreeMap<FrameId, SceneFrame>) {
        let mut records = Vec::new();
        for o in self.objects.iter().rev() {
            if !o.scripted
                && o.item.id > GAMEITEM_SPECIAL_ACTION
                && o.flags == (USINGF_DELETE | USINGF_FRAME)
            {
                let (pos, rot) = o
                    .frame
                    .and_then(|fid| frames.get(&fid))
                    .map(|f| (f.world_pos(), f.world_rot()))
                    .unwrap_or((o.pos, Quat::IDENTITY));
                records.push(UsingObjectSaveRecord {
                    item: o.item,
                    pos,
                    rot,
                    radius_sq: o.radius_sq,
                });
            }
        }
        for w in self.saved_weapons.iter().rev() {
            records.push(*w);
        }
        let count = i32::try_from(records.len()).unwrap_or(i32::MAX);
        out.extend_from_slice(&count.to_le_bytes());
        for rec in &records {
            rec.write_le(out);
        }
    }

    pub fn save_game_load_staged(
        data: &[u8],
        cursor: &mut usize,
    ) -> Option<Vec<UsingObjectSaveRecord>> {
        let count_raw = read_i32_le(data, cursor)?;
        if count_raw < 0 {
            return None;
        }
        let count = count_raw as usize;
        if count > MAX_DESERIALIZED_COUNT {
            return None;
        }
        let needed = count.checked_mul(USING_OBJECT_SAVEGAME_SIZE)?;
        if data.len().saturating_sub(*cursor) < needed {
            return None;
        }
        let mut loaded = Vec::with_capacity(count);
        for _ in 0..count {
            loaded.push(UsingObjectSaveRecord::read_le(data, cursor)?);
        }
        Some(loaded)
    }
}

/// Placed carryable box (`C_game::S_box_placement`, `game.h:342`).
#[derive(Clone, Debug, PartialEq)]
pub struct BoxPlacement {
    pub frame: FrameId,
    pub using_object_id: u32,
    pub coll: DynamicCollObject,
    pub id: i32,
    pub on: bool,
}

/// Box drop-off destination (`C_game::S_box_dest`, `game.h:357`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BoxDest {
    pub frame: FrameId,
    pub id: i32,
}

// ============================================================================
// SaveGame Sub-Structures (Inventory, Sledovacka, IShow, HUD)
// ============================================================================

/// Serialized inventory record (`G_Inventory`, `g_inventory.h:46`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InventorySaveRecord {
    pub flags: u32,
    pub right_hand: GameItem,
    pub car_item: GameItem,
    pub pockets: Vec<GameItem>,
    pub big_weapon: GameItem,
    pub items: Vec<GameItem>,
}

impl Default for InventorySaveRecord {
    fn default() -> Self {
        Self {
            flags: 1,
            right_hand: GameItem::default(),
            car_item: GameItem::default(),
            pockets: vec![GameItem::default(); 5],
            big_weapon: GameItem::default(),
            items: vec![GameItem::default(); 4],
        }
    }
}

impl InventorySaveRecord {
    pub fn save_game_get_size(&self) -> u32 {
        INVENTORY_SAVE_SIZE as u32
    }

    pub fn save_game_save(&self, out: &mut Vec<u8>) {
        out.extend_from_slice(&self.flags.to_le_bytes());
        self.right_hand.write_le(out);
        self.car_item.write_le(out);
        for i in 0..5 {
            self.pockets
                .get(i)
                .copied()
                .unwrap_or_default()
                .write_le(out);
        }
        self.big_weapon.write_le(out);
        for i in 0..4 {
            self.items.get(i).copied().unwrap_or_default().write_le(out);
        }
    }

    pub fn save_game_load(data: &[u8], cursor: &mut usize) -> Option<Self> {
        if data.len().saturating_sub(*cursor) < INVENTORY_SAVE_SIZE {
            return None;
        }
        let flags = read_u32_le(data, cursor)?;
        let right_hand = GameItem::read_le(data, cursor)?;
        let car_item = GameItem::read_le(data, cursor)?;
        let mut pockets = Vec::with_capacity(5);
        for _ in 0..5 {
            pockets.push(GameItem::read_le(data, cursor)?);
        }
        let big_weapon = GameItem::read_le(data, cursor)?;
        let mut items = Vec::with_capacity(4);
        for _ in 0..4 {
            items.push(GameItem::read_le(data, cursor)?);
        }
        Some(Self {
            flags,
            right_hand,
            car_item,
            pockets,
            big_weapon,
            items,
        })
    }
}

/// Embedded chase-manager (`C_sledovacka`) save payload.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SledovackaSaveState {
    pub version: u8,
    pub payload: Vec<u8>,
    pub force_save_fail: bool,
}

impl Default for SledovackaSaveState {
    fn default() -> Self {
        Self {
            version: SLEDOVACKA_SAVEGAME_VERSION,
            payload: Vec::new(),
            force_save_fail: false,
        }
    }
}

impl SledovackaSaveState {
    /// 1-byte version + 4-byte payload length + payload bytes.
    pub fn save_game_get_size(&self) -> u32 {
        let bytes = 5usize.saturating_add(self.payload.len());
        u32::try_from(bytes).unwrap_or(u32::MAX)
    }

    pub fn save_game_save(&self, out: &mut Vec<u8>) -> bool {
        if self.force_save_fail {
            return false;
        }
        out.push(self.version);
        let len = u32::try_from(self.payload.len()).unwrap_or(u32::MAX);
        out.extend_from_slice(&len.to_le_bytes());
        out.extend_from_slice(&self.payload);
        true
    }

    pub fn save_game_load_staged(data: &[u8], cursor: &mut usize) -> Option<Self> {
        let version = read_u8(data, cursor)?;
        if version != SLEDOVACKA_SAVEGAME_VERSION {
            return None;
        }
        let len = read_u32_le(data, cursor)? as usize;
        if len > MAX_DESERIALIZED_COUNT * 16 {
            return None;
        }
        let end = cursor.checked_add(len)?;
        let payload = data.get(*cursor..end)?.to_vec();
        *cursor = end;
        Some(Self {
            version,
            payload,
            force_save_fail: false,
        })
    }
}

/// Active video/music stream (`C_game::S_i_show`, `game.h:291`).
#[derive(Clone, Debug, PartialEq)]
pub struct IShowEntry {
    pub id: i32,
    pub flags: u32,
    pub name: Option<String>,
    pub volume: f32,
    /// Mirrors `IShow *show != NULL`.
    pub has_show: bool,
    /// Mirrors `IShow::GetEvent()` (0 means still playing / no completion event).
    pub event: u32,
    pub playing: bool,
    pub paused: bool,
    pub current_pos: u32,
    /// Actual volume on the `IShow` instance (`GetVolume` / `SetVolume`).
    pub applied_volume: f32,
}

impl Default for IShowEntry {
    fn default() -> Self {
        Self {
            id: 0,
            flags: 0,
            name: None,
            volume: 1.0,
            has_show: true,
            event: 0,
            playing: false,
            paused: false,
            current_pos: 0,
            applied_volume: 1.0,
        }
    }
}

/// Active volume fade on a stream (`C_game::S_i_show_fade`, `game.h:300`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct IShowFade {
    pub id: i32,
    pub from: f32,
    pub to: f32,
    pub time: i16,
    pub length: i16,
}

impl IShowFade {
    pub fn write_le(&self, out: &mut Vec<u8>) {
        out.extend_from_slice(&self.id.to_le_bytes());
        out.extend_from_slice(&sanitize_f32(self.from, 0.0).to_le_bytes());
        out.extend_from_slice(&sanitize_f32(self.to, 0.0).to_le_bytes());
        out.extend_from_slice(&self.time.to_le_bytes());
        out.extend_from_slice(&self.length.to_le_bytes());
    }

    pub fn read_le(data: &[u8], cursor: &mut usize) -> Option<Self> {
        let id = read_i32_le(data, cursor)?;
        let from = sanitize_f32(read_f32_le(data, cursor)?, 0.0);
        let to = sanitize_f32(read_f32_le(data, cursor)?, 0.0);
        let time = read_i16_le(data, cursor)?;
        let length = read_i16_le(data, cursor)?;
        Some(Self {
            id,
            from,
            to,
            time,
            length,
        })
    }
}

/// HUD indicators state touched by `SaveGameSave`/`SaveGameLoad` (`mafiaIndicators`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HudIndicatorsState {
    pub show_flags: u32,
    pub timer_interval: u32,
    pub timer_hour: u32,
    pub timer_minute: u32,
    pub timer_second: u32,
    pub bonus_count: i32,
}

impl Default for HudIndicatorsState {
    fn default() -> Self {
        Self {
            show_flags: 0,
            timer_interval: 0,
            timer_hour: 0,
            timer_minute: 0,
            timer_second: 0,
            bonus_count: BONUS_NONE,
        }
    }
}

// ============================================================================
// Shoot Lights, Paused Sounds, Scratches, Hydrants, Inter-City, RoadBlock
// ============================================================================

/// Muzzle/shot flash light slot (`C_game::S_shoot_light`, `game.h:389`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ShootLight {
    pub light: FrameId,
    pub time: i32,
    pub flags: u16,
}

impl Default for ShootLight {
    fn default() -> Self {
        Self {
            light: 0,
            time: -1,
            flags: 0,
        }
    }
}

/// Paused sound record (`C_game::S_stop_sounds`, `game.h:254`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StopSoundEntry {
    pub sound: FrameId,
    pub volume: f32,
    pub volume_out: f32,
    pub loop_flag: bool,
    pub time: u32,
}

/// Vehicle scratch projector slot (`C_game::S_scratch`, `game.h:404`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ScratchEntry {
    pub frame: Option<FrameId>,
    pub car: Option<ActorId>,
    pub car_frame: Option<FrameId>,
    pub hits: i32,
}

/// Hydrant water spray & looping sound (`C_game::S_hydrant`, `game.h:245`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HydrantEntry {
    pub particle: i32,
    pub blocked: bool,
    pub pos: Vec3,
    pub frame: Option<FrameId>,
}

/// Spawned particle record for verification of `AddHydrant`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ParticleSpawn {
    pub id: i32,
    pub kind: i32,
    pub pos: Vec3,
    pub dir: Vec3,
    pub flags: u32,
    pub frame: Option<FrameId>,
}

/// Specification for one inter-city boundary collision box (`AddInterCityBox`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct InterCityBoxSpec {
    pub pos: Vec3,
    pub axis: Vec3,
    pub angle_deg: f32,
    pub scale: Vec3,
}

/// One created inter-city boundary collision box (`C_game::InterCity_GameInit`).
#[derive(Clone, Debug, PartialEq)]
pub struct InterCityBox {
    pub frame: FrameId,
    pub coll: DynamicCollObject,
    pub matrix: Mat4,
    pub inv_matrix: Mat4,
}

/// Road block entry (`C_game::S_RoadBlock`, `game.h:204`).
///
/// Covers:
/// - `C_game::S_RoadBlock::operator=` (`0x005bca20`) -> [`RoadBlock::assign_from`]
/// - `C_game::S_RoadBlock::`scalar deleting destructor'` (`0x005bcbc0`) -> [`RoadBlock::destroy`]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RoadBlock {
    pub node: u16,
    pub active: bool,
    pub actors: Vec<u32>,
}

impl RoadBlock {
    pub fn new(node: u16, active: bool, actors: Vec<u32>) -> Self {
        Self {
            node,
            active,
            actors,
        }
    }

    /// Port of `C_game::S_RoadBlock::operator=` (VA `0x005bca20`, `game/mission/game.h:204`).
    ///
    /// Copies `node`, `active`, and the `actors` vector contents from `other` into `self`,
    /// reusing existing capacity when possible.
    pub fn assign_from(&mut self, other: &Self) {
        self.node = other.node;
        self.active = other.active;
        self.actors.clear();
        self.actors.extend_from_slice(&other.actors);
    }

    /// Port of `C_game::S_RoadBlock::`scalar deleting destructor'` (VA `0x005bcbc0`,
    /// `game/mission/game.cpp` / `game.h:1392`).
    ///
    /// Releases the owned `actors` storage and resets the road block's fields.
    pub fn destroy(&mut self) {
        let drained = std::mem::take(&mut self.actors);
        drop(drained);
        self.node = 0;
        self.active = false;
    }
}

// ============================================================================
// Binary Serialization Helpers
// ============================================================================

fn write_vec3_le(out: &mut Vec<u8>, v: Vec3) {
    out.extend_from_slice(&sanitize_f32(v.x, 0.0).to_le_bytes());
    out.extend_from_slice(&sanitize_f32(v.y, 0.0).to_le_bytes());
    out.extend_from_slice(&sanitize_f32(v.z, 0.0).to_le_bytes());
}

fn write_quat_le(out: &mut Vec<u8>, q: Quat) {
    out.extend_from_slice(&sanitize_f32(q.s, 1.0).to_le_bytes());
    out.extend_from_slice(&sanitize_f32(q.x, 0.0).to_le_bytes());
    out.extend_from_slice(&sanitize_f32(q.y, 0.0).to_le_bytes());
    out.extend_from_slice(&sanitize_f32(q.z, 0.0).to_le_bytes());
}

fn read_u8(data: &[u8], cursor: &mut usize) -> Option<u8> {
    let b = *data.get(*cursor)?;
    *cursor = cursor.checked_add(1)?;
    Some(b)
}

fn read_i16_le(data: &[u8], cursor: &mut usize) -> Option<i16> {
    let end = cursor.checked_add(2)?;
    let s = data.get(*cursor..end)?;
    *cursor = end;
    Some(i16::from_le_bytes([s[0], s[1]]))
}

fn read_i32_le(data: &[u8], cursor: &mut usize) -> Option<i32> {
    let end = cursor.checked_add(4)?;
    let s = data.get(*cursor..end)?;
    *cursor = end;
    Some(i32::from_le_bytes([s[0], s[1], s[2], s[3]]))
}

fn read_u32_le(data: &[u8], cursor: &mut usize) -> Option<u32> {
    let end = cursor.checked_add(4)?;
    let s = data.get(*cursor..end)?;
    *cursor = end;
    Some(u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
}

fn read_f32_le(data: &[u8], cursor: &mut usize) -> Option<f32> {
    let bits = read_u32_le(data, cursor)?;
    Some(f32::from_bits(bits))
}

fn read_vec3_le(data: &[u8], cursor: &mut usize) -> Option<Vec3> {
    let x = sanitize_f32(read_f32_le(data, cursor)?, 0.0);
    let y = sanitize_f32(read_f32_le(data, cursor)?, 0.0);
    let z = sanitize_f32(read_f32_le(data, cursor)?, 0.0);
    Some(Vec3::new(x, y, z))
}

fn read_quat_le(data: &[u8], cursor: &mut usize) -> Option<Quat> {
    let s = sanitize_f32(read_f32_le(data, cursor)?, 1.0);
    let x = sanitize_f32(read_f32_le(data, cursor)?, 0.0);
    let y = sanitize_f32(read_f32_le(data, cursor)?, 0.0);
    let z = sanitize_f32(read_f32_le(data, cursor)?, 0.0);
    Some(Quat::new(s, x, y, z))
}

// ============================================================================
// GameMissionWorld (C_game Part B)
// ============================================================================

/// Self-contained world/effects/savegame subsystem of `C_game` (Part B).
#[derive(Clone, Debug)]
pub struct GameMissionWorld {
    // Scene graph & ID allocators
    pub frames: BTreeMap<FrameId, SceneFrame>,
    pub next_frame_id: FrameId,
    pub primary_sector: FrameId,
    pub backdrop_sector: FrameId,
    pub active_camera_pos: Vec3,
    pub scene_ambient_lightness: f32,

    // Cars & player box state
    pub cars: BTreeMap<ActorId, CarState>,
    pub player_carrying_box: bool,
    pub player_box_index: i32,

    // Box placement state
    pub frame_placements: Vec<FramePlacement>,
    pub box_placement_temp: Vec<BoxPlacementTemp>,
    pub boxes: Vec<BoxPlacement>,
    pub box_dests: Vec<BoxDest>,
    pub dest_using_object_id: u32,
    pub using_object: UsingObjectManager,
    pub dynamic_colls: BTreeMap<u32, DynamicCollObject>,
    pub next_coll_id: u32,

    // Mission / SaveGame state
    pub game_time: i32,
    pub game_frames: i32,
    pub mission_number: i32,
    pub keep_mission_number: bool,
    pub hud: HudIndicatorsState,
    pub music_volume: f32,
    pub score_on: bool,
    pub score: i32,
    pub sledovacka: SledovackaSaveState,
    pub inventory_stack: Vec<InventorySaveRecord>,
    pub character_stack: Vec<f32>,
    pub float_stack: Vec<f32>,
    pub i_shows: Vec<IShowEntry>,
    pub i_show_fades: Vec<IShowFade>,
    pub next_i_show_id: i32,
    pub city_music: i32,
    pub city_music_old: i32,

    // Shoot lights
    pub shoot_lights: Vec<ShootLight>,

    // Sound pause / resume
    pub stop_sounds: Vec<StopSoundEntry>,
    pub paused_i_shows: Vec<i32>,
    pub dabing_paused: bool,

    // Vehicle scratches
    pub scratches: Vec<ScratchEntry>,
    pub track_textures: Vec<Option<TextureId>>,

    // Dead humans & hydrants
    pub dead_humans: Vec<ActorId>,
    pub particles_option: i32,
    pub hydrants: Vec<HydrantEntry>,
    pub spawned_particles: Vec<ParticleSpawn>,
    pub next_particle_id: i32,

    // Inter-city barriers & road blocks
    pub inter_city_boxes: Vec<InterCityBox>,
    pub num_inter_city: usize,
    pub road_blocks: Vec<RoadBlock>,

    // Deterministic PRNG state (replaces C `rnd()` in `[0, 1]`)
    rng_state: u64,
}

impl Default for GameMissionWorld {
    fn default() -> Self {
        Self::new()
    }
}

impl GameMissionWorld {
    /// Creates an initialized `GameMissionWorld` with primary/backdrop sectors,
    /// 10 shoot light frames, and 100 scratch projector frames ready to use.
    pub fn new() -> Self {
        let mut world = Self {
            frames: BTreeMap::new(),
            next_frame_id: 1,
            primary_sector: 0,
            backdrop_sector: 0,
            active_camera_pos: Vec3::ZERO,
            scene_ambient_lightness: 0.75,

            cars: BTreeMap::new(),
            player_carrying_box: false,
            player_box_index: -1,

            frame_placements: Vec::new(),
            box_placement_temp: Vec::new(),
            boxes: Vec::new(),
            box_dests: Vec::new(),
            dest_using_object_id: 1,
            using_object: UsingObjectManager {
                objects: Vec::new(),
                saved_weapons: Vec::new(),
                next_id: 2,
            },
            dynamic_colls: BTreeMap::new(),
            next_coll_id: 1,

            game_time: 0,
            game_frames: 0,
            mission_number: 0,
            keep_mission_number: false,
            hud: HudIndicatorsState::default(),
            music_volume: 1.0,
            score_on: false,
            score: 0,
            sledovacka: SledovackaSaveState::default(),
            inventory_stack: Vec::new(),
            character_stack: Vec::new(),
            float_stack: Vec::new(),
            i_shows: Vec::new(),
            i_show_fades: Vec::new(),
            next_i_show_id: 0,
            city_music: -1,
            city_music_old: -1,

            shoot_lights: Vec::with_capacity(NUM_SHOOT_LIGHTS),

            stop_sounds: Vec::new(),
            paused_i_shows: Vec::new(),
            dabing_paused: false,

            scratches: Vec::with_capacity(MAX_SCRATCHES),
            track_textures: vec![None; NUM_TRACK_TEXTURES],

            dead_humans: Vec::new(),
            particles_option: OPTION_HIGH,
            hydrants: Vec::new(),
            spawned_particles: Vec::new(),
            next_particle_id: 1,

            inter_city_boxes: Vec::new(),
            num_inter_city: 0,
            road_blocks: Vec::new(),

            rng_state: 0x5EED_CAFE_1930_u64,
        };

        world.primary_sector = world.create_frame(FrameType::Sector);
        world.backdrop_sector = world.create_frame(FrameType::Sector);
        world.track_textures[TRACK_TEXTURE_SCRATCH] = Some(9009);

        for _ in 0..NUM_SHOOT_LIGHTS {
            let light_frm = world.create_frame(FrameType::Light);
            if let Some(f) = world.frames.get_mut(&light_frm) {
                f.on = false;
            }
            world.shoot_lights.push(ShootLight {
                light: light_frm,
                time: -1,
                flags: 0,
            });
        }

        for _ in 0..MAX_SCRATCHES {
            let proj_frm = world.create_frame(FrameType::Visual);
            if let Some(f) = world.frames.get_mut(&proj_frm) {
                f.visual_type = Some(VisualType::Projector);
                f.on = false;
                f.projector = Some(ProjectorFrameState::default());
            }
            world.scratches.push(ScratchEntry {
                frame: Some(proj_frm),
                car: None,
                car_frame: None,
                hits: 0,
            });
        }

        world
    }

    /// Deterministic PRNG in `[0.0, 1.0]` (replaces `rnd()`).
    pub fn next_rnd(&mut self) -> f32 {
        self.rng_state = self
            .rng_state
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        let bits = ((self.rng_state >> 40) as u32) & 0x00ff_ffff;
        (bits as f32) / (0x00ff_ffff_u32 as f32)
    }

    // ------------------------------------------------------------------------
    // Scene Graph Helpers
    // ------------------------------------------------------------------------

    pub fn create_frame(&mut self, frame_type: FrameType) -> FrameId {
        let id = self.next_frame_id;
        self.next_frame_id = self.next_frame_id.wrapping_add(1).max(1);
        self.frames.insert(id, SceneFrame::new(id, frame_type));
        id
    }

    pub fn register_car(&mut self, mut car: CarState) -> ActorId {
        if let Some(f) = self.frames.get_mut(&car.frame) {
            f.actor = Some(car.actor_id);
            f.actor_type = Some(ActorType::Car);
        }
        car.mass = sanitize_f32(car.mass, 1000.0);
        let id = car.actor_id;
        self.cars.insert(id, car);
        id
    }

    pub fn set_frame_pos(&mut self, frm: FrameId, pos: Vec3) {
        if let Some(f) = self.frames.get_mut(&frm) {
            f.local_pos = pos.sanitized();
            f.local_matrix.set_row(3, f.local_pos);
        }
    }

    pub fn set_frame_dir(&mut self, frm: FrameId, dir: Vec3, roll: f32) {
        if let Some(f) = self.frames.get_mut(&frm) {
            let clean = dir.sanitized();
            f.local_dir = clean;
            let m = Mat4::from_dir_roll(clean, roll);
            f.local_rot = Quat::from_matrix(&m);
            f.rebuild_local_matrix();
        }
    }

    pub fn set_frame_dir1(&mut self, frm: FrameId, dir: Vec3, up: Vec3) {
        if let Some(f) = self.frames.get_mut(&frm) {
            let clean = dir.sanitized();
            f.local_dir = clean;
            let m = Mat4::from_dir_up(clean, up);
            f.local_rot = Quat::from_matrix(&m);
            f.rebuild_local_matrix();
        }
    }

    pub fn set_frame_rot(&mut self, frm: FrameId, rot: Quat) {
        if let Some(f) = self.frames.get_mut(&frm) {
            f.local_rot = rot.normalized();
            f.rebuild_local_matrix();
        }
    }

    pub fn set_frame_scale(&mut self, frm: FrameId, scale: Vec3) {
        if let Some(f) = self.frames.get_mut(&frm) {
            f.local_scale = scale.sanitized();
            f.rebuild_local_matrix();
        }
    }

    pub fn update_frame(&mut self, frm: FrameId) {
        self.update_frame_depth(frm, 0);
    }

    fn update_frame_depth(&mut self, frm: FrameId, depth: usize) {
        if depth >= MAX_TREE_DEPTH {
            return;
        }
        let parent_world = self
            .frames
            .get(&frm)
            .and_then(|f| f.parent)
            .and_then(|pid| self.frames.get(&pid))
            .map(|p| p.world_matrix);

        let children = if let Some(f) = self.frames.get_mut(&frm) {
            f.rebuild_local_matrix();
            f.world_matrix = match parent_world {
                Some(pm) => f.local_matrix.mul_affine(&pm),
                None => f.local_matrix,
            };
            f.update_count = f.update_count.saturating_add(1);
            f.children.clone()
        } else {
            return;
        };

        for child in children {
            self.update_frame_depth(child, depth + 1);
        }
    }

    fn is_ancestor(&self, candidate_ancestor: FrameId, mut node: FrameId) -> bool {
        for _ in 0..MAX_TREE_DEPTH {
            if node == candidate_ancestor {
                return true;
            }
            match self.frames.get(&node).and_then(|f| f.parent) {
                Some(p) => node = p,
                None => return false,
            }
        }
        false
    }

    pub fn link_frame(&mut self, frm: FrameId, new_parent: Option<FrameId>, flags: u32) {
        if !self.frames.contains_key(&frm) {
            return;
        }
        if let Some(np) = new_parent {
            if !self.frames.contains_key(&np) || self.is_ancestor(frm, np) {
                return;
            }
        }
        let old_world = self.frames[&frm].world_matrix;
        let old_parent = self.frames[&frm].parent;
        if let Some(op) = old_parent {
            if let Some(pf) = self.frames.get_mut(&op) {
                pf.children.retain(|&c| c != frm);
            }
        }
        if let Some(f) = self.frames.get_mut(&frm) {
            f.parent = new_parent;
        }
        if let Some(np) = new_parent {
            if let Some(pf) = self.frames.get_mut(&np) {
                if !pf.children.contains(&frm) {
                    pf.children.push(frm);
                }
            }
        }
        if (flags & I3DLINK_UPDMATRIX) != 0 {
            let parent_inv = new_parent
                .and_then(|np| self.frames.get(&np))
                .map(|p| p.world_matrix.inverse().0)
                .unwrap_or(Mat4::IDENTITY);
            let new_local = old_world.mul_affine(&parent_inv);
            if let Some(f) = self.frames.get_mut(&frm) {
                f.local_pos = new_local.translation();
                f.local_scale = new_local.get_scale();
                f.local_rot = Quat::from_matrix(&new_local);
                f.local_matrix = new_local;
                f.world_matrix = old_world;
            }
        } else {
            self.update_frame(frm);
        }
    }

    fn dyn_insert(&mut self, coll: &mut DynamicCollObject) {
        if coll.coll_id == 0 {
            coll.coll_id = self.next_coll_id;
            self.next_coll_id = self.next_coll_id.wrapping_add(1).max(1);
        }
        coll.inserted = true;
        self.dynamic_colls.insert(coll.coll_id, coll.clone());
    }

    fn dyn_erase(&mut self, coll: &mut DynamicCollObject) {
        coll.inserted = false;
        if coll.coll_id != 0 {
            self.dynamic_colls.remove(&coll.coll_id);
        }
    }

    fn add_frame_placement(&mut self, frm: FrameId) {
        if self.frame_placements.iter().any(|p| p.frame == frm) {
            return;
        }
        if let Some(f) = self.frames.get(&frm) {
            self.frame_placements.push(FramePlacement {
                frame: frm,
                pos: f.local_pos,
                rot: f.local_rot,
                scale: f.local_scale,
                parent: f.parent,
                on: f.on,
            });
        }
    }

    // ------------------------------------------------------------------------
    // Supporting Box Placement Methods (called by assigned Part B functions)
    // ------------------------------------------------------------------------

    /// Helper mirror of `C_game::BoxPlacementAdd` (`0x5b2a00`).
    pub fn box_placement_add(&mut self, frm: FrameId, id: i32) {
        for i in (0..self.boxes.len()).rev() {
            if self.boxes[i].frame == frm {
                if self.boxes[i].id == BOXID_NONE {
                    self.boxes[i].id = id;
                }
                return;
            }
        }
        if !self.frames.contains_key(&frm) {
            return;
        }
        let mut on_actor = false;
        let mut cursor = self.frames[&frm].parent;
        for _ in 0..MAX_TREE_DEPTH {
            let Some(pid) = cursor else {
                break;
            };
            if let Some(pf) = self.frames.get(&pid) {
                if pf.actor.is_some() {
                    on_actor = true;
                    break;
                }
                cursor = pf.parent;
            } else {
                break;
            }
        }
        let (vol, world_scale, world_matrix) = {
            let f = &self.frames[&frm];
            (f.hr_bound_volume, f.world_scale(), f.world_matrix)
        };
        let max_s = world_scale.x.max(world_scale.y).max(world_scale.z);
        let (inv_matrix, _) = world_matrix.inverse();
        let mut coll = DynamicCollObject {
            coll_id: 0,
            coll_type: DYNCOLL_OBB,
            frame: Some(frm),
            flags: DYNCOLLF_BOX,
            bsphere: BSphere {
                pos: vol.bsphere.pos.transform(&world_matrix),
                radius: max_s * vol.bsphere.radius,
            },
            bbox: vol.bbox,
            matrix: world_matrix,
            inv_matrix,
            owner: None,
            inserted: false,
        };
        if !on_actor {
            self.dyn_insert(&mut coll);
        }
        let using_object_id = self.using_object.next_id;
        self.using_object.next_id = self.using_object.next_id.wrapping_add(1).max(2);
        self.boxes.push(BoxPlacement {
            frame: frm,
            using_object_id,
            coll,
            id,
            on: true,
        });
    }

    /// Helper mirror of `C_game::BoxPlacementDel` (`0x5b2ee0`).
    pub fn box_placement_del(&mut self, frm: FrameId) {
        for i in (0..self.boxes.len()).rev() {
            if self.boxes[i].frame == frm {
                let mut removed = self.boxes.swap_remove(i);
                self.dyn_erase(&mut removed.coll);
                self.using_object.del_by_id(removed.using_object_id);
                return;
            }
        }
    }

    /// Helper mirror of `C_game::BoxPlacementRecompile` (`0x5b2fc0`).
    pub fn box_placement_recompile(&mut self) {
        let len = self.boxes.len();
        for i in (0..len).rev() {
            if self.boxes[i].id == BOXID_NONE {
                continue;
            }
            let pos_i = self
                .frames
                .get(&self.boxes[i].frame)
                .map(|f| f.world_pos())
                .unwrap_or(Vec3::ZERO);
            let mut covered = false;
            for j in (0..len).rev() {
                if i == j || !self.boxes[i].on || !self.boxes[j].on {
                    continue;
                }
                let pos_j = self
                    .frames
                    .get(&self.boxes[j].frame)
                    .map(|f| f.world_pos())
                    .unwrap_or(Vec3::ZERO);
                let d = pos_j.sub_vec(pos_i);
                if d.y > 0.2 && d.y < 1.0 && d.x * d.x + d.z * d.z < 0.4 {
                    covered = true;
                    break;
                }
            }
            if !covered && self.boxes[i].on {
                let obj = UsingObject {
                    id: self.boxes[i].using_object_id,
                    pos: pos_i,
                    radius_sq: 0.5,
                    flags: 0,
                    frame: Some(self.boxes[i].frame),
                    actor: None,
                    sector: None,
                    scripted: false,
                    item: GameItem {
                        id: GAMEITEM_SPECIAL_ACTION,
                        clip_out: 0,
                        ammo_loaded: USING_ACTION_PICK_UP_BOX,
                        ammo_spare: 0,
                        using_object_tag: self.boxes[i].using_object_id,
                    },
                };
                self.using_object.add_or_update(obj);
            } else {
                self.using_object.del_by_id(self.boxes[i].using_object_id);
            }
        }
    }

    /// Helper mirror of `C_game::BoxPlacementDestAdd` (`0x5b3220`).
    pub fn box_placement_dest_add(&mut self, frm: FrameId, id: i32) {
        for i in (0..self.box_dests.len()).rev() {
            if self.box_dests[i].frame == frm {
                return;
            }
        }
        self.box_dests.push(BoxDest { frame: frm, id });
    }

    fn find_box_dest(&self, id: i32) -> Option<usize> {
        (0..self.box_dests.len())
            .rev()
            .find(|&i| self.box_dests[i].id == id)
    }

    /// Helper mirror of `C_game::BoxPlacement_SaveInfo` (`0x5b36b0`).
    pub fn box_placement_save_info(&mut self, frm: FrameId) {
        self.add_frame_placement(frm);
        for i in (0..self.box_placement_temp.len()).rev() {
            if self.box_placement_temp[i].frame == frm {
                self.box_placement_temp.swap_remove(i);
            }
        }
        if let Some(f) = self.frames.get(&frm) {
            self.box_placement_temp.push(BoxPlacementTemp {
                frame: frm,
                parent: f.parent,
                pos: f.local_pos,
                dir: f.local_dir,
            });
        }
    }

    /// Helper mirror of `C_game::BoxPlacementDestSetOU` (`0x5b33f0`).
    pub fn box_placement_dest_set_ou(&mut self, on: bool, frm: FrameId) -> i32 {
        self.using_object.del_by_id(self.dest_using_object_id);
        if self.box_dests.is_empty() || !on {
            return -1;
        }
        let mut found = None;
        for i in (0..self.boxes.len()).rev() {
            if self.boxes[i].frame == frm {
                found = Some((i, self.boxes[i].id));
                break;
            }
        }
        let Some((_, box_id)) = found else {
            return -1;
        };
        let Some(dest_idx) = self.find_box_dest(box_id) else {
            return -1;
        };
        let dest_frame = self.box_dests[dest_idx].frame;
        let dest_pos = self
            .frames
            .get(&dest_frame)
            .map(|f| f.world_pos())
            .unwrap_or(Vec3::ZERO);
        let obj = UsingObject {
            id: self.dest_using_object_id,
            pos: dest_pos,
            radius_sq: 1.0,
            flags: 0,
            frame: Some(dest_frame),
            actor: None,
            sector: None,
            scripted: false,
            item: GameItem {
                id: GAMEITEM_SPECIAL_ACTION,
                clip_out: 0,
                ammo_loaded: USING_ACTION_DROP_BOX,
                ammo_spare: 0,
                using_object_tag: self.dest_using_object_id,
            },
        };
        self.using_object.add_or_update(obj);
        self.box_placement_save_info(frm);
        box_id
    }

    /// Helper mirror of `C_game::BoxPlacementReposeDestPlayer` (`0x5b3590`).
    pub fn box_placement_repose_dest_player(&mut self) {
        if !self.player_carrying_box {
            return;
        }
        self.using_object.del_by_id(self.dest_using_object_id);
        let Some(dest_idx) = self.find_box_dest(self.player_box_index) else {
            return;
        };
        let dest_frame = self.box_dests[dest_idx].frame;
        let dest_pos = self
            .frames
            .get(&dest_frame)
            .map(|f| f.world_pos())
            .unwrap_or(Vec3::ZERO);
        let obj = UsingObject {
            id: self.dest_using_object_id,
            pos: dest_pos,
            radius_sq: 1.0,
            flags: 0,
            frame: Some(dest_frame),
            actor: None,
            sector: None,
            scripted: false,
            item: GameItem {
                id: GAMEITEM_SPECIAL_ACTION,
                clip_out: 0,
                ammo_loaded: USING_ACTION_DROP_BOX,
                ammo_spare: 0,
                using_object_tag: self.dest_using_object_id,
            },
        };
        self.using_object.add_or_update(obj);
    }

    // ========================================================================
    // Assigned Function 1: C_game::BoxPlacement_RestoreInfo (0x005b3b10)
    // ========================================================================

    /// Port of `C_game::BoxPlacement_RestoreInfo` (VA `0x005b3b10`, `game.cpp:5251`).
    ///
    /// Restores `frm` to the local position, direction, and parent saved by
    /// `BoxPlacement_SaveInfo`, updates the frame, and removes the saved entry
    /// via swap-remove.
    pub fn box_placement_restore_info(&mut self, frm: FrameId) -> bool {
        for i in (0..self.box_placement_temp.len()).rev() {
            if self.box_placement_temp[i].frame == frm {
                let saved = self.box_placement_temp.swap_remove(i);
                self.set_frame_pos(frm, saved.pos);
                self.set_frame_dir(frm, saved.dir, 0.0);
                self.update_frame(frm);
                self.link_frame(frm, saved.parent, 0);
                return true;
            }
        }
        false
    }

    // ========================================================================
    // Assigned Function 2: C_game::BoxPlacement_GetStartPoint (0x005b3c00)
    // ========================================================================

    /// Port of `C_game::BoxPlacement_GetStartPoint` (VA `0x005b3c00`, `game.cpp:5268`).
    ///
    /// Returns the world-space start position of `frm` (its saved local position
    /// transformed by its saved parent's world matrix), or `None` if not saved.
    pub fn box_placement_get_start_point(&self, frm: FrameId) -> Option<Vec3> {
        for i in (0..self.box_placement_temp.len()).rev() {
            if self.box_placement_temp[i].frame == frm {
                let saved = self.box_placement_temp[i];
                let parent_mat = saved
                    .parent
                    .and_then(|pid| self.frames.get(&pid))
                    .map(|pf| pf.world_matrix)
                    .unwrap_or(Mat4::IDENTITY);
                return Some(saved.pos.transform(&parent_mat));
            }
        }
        None
    }

    // ========================================================================
    // Assigned Function 3: C_game::BoxPlacementGetNextDest (0x005b3c80)
    // ========================================================================

    /// Port of `C_game::BoxPlacementGetNextDest` (VA `0x005b3c80`, `game.cpp:5284`).
    ///
    /// Moves `frm` to `dest`'s local transform and parent, consumes `dest` from
    /// `box_dests`, and re-registers `frm` with `BOXID_NONE` unless it rests on
    /// a non-car actor. When on a car, enables or disables pickup & dynamic
    /// collision according to the car's `special_dynamic_colls` flag.
    pub fn box_placement_get_next_dest(&mut self, frm: Option<FrameId>, dest: Option<FrameId>) {
        let (Some(frm), Some(dest)) = (frm, dest) else {
            return;
        };
        let Some((dest_pos, dest_dir, dest_parent)) = self
            .frames
            .get(&dest)
            .map(|d| (d.local_pos, d.local_dir, d.parent))
        else {
            return;
        };
        self.set_frame_pos(frm, dest_pos);
        self.set_frame_dir(frm, dest_dir, 0.0);
        self.update_frame(frm);
        self.link_frame(frm, dest_parent, 0);

        // Preserve order on erase, matching `box_dests.erase(box_dests.begin() + i)`.
        for i in (0..self.box_dests.len()).rev() {
            if self.box_dests[i].frame == dest {
                self.box_dests.remove(i);
                break;
            }
        }

        // Walk up from `dest` looking for the first frame owned by an actor.
        let mut found_actor: Option<(ActorId, ActorType)> = None;
        let mut cursor = Some(dest);
        for _ in 0..MAX_TREE_DEPTH {
            let Some(fid) = cursor else {
                break;
            };
            let Some(f) = self.frames.get(&fid) else {
                break;
            };
            if let Some(aid) = f.actor {
                found_actor = Some((aid, f.actor_type.unwrap_or(ActorType::Other)));
                break;
            }
            cursor = f.parent;
        }

        if let Some((actor_id, actor_type)) = found_actor {
            if actor_type == ActorType::Car {
                self.box_placement_add(frm, BOXID_NONE);
                let spec_colls = self
                    .cars
                    .get(&actor_id)
                    .map(|c| c.special_dynamic_colls)
                    .unwrap_or(false);
                if !spec_colls {
                    for i in (0..self.boxes.len()).rev() {
                        if self.boxes[i].frame == frm {
                            self.boxes[i].on = false;
                            let mut coll = self.boxes[i].coll.clone();
                            self.dyn_erase(&mut coll);
                            self.boxes[i].coll = coll;
                            break;
                        }
                    }
                } else {
                    for i in (0..self.boxes.len()).rev() {
                        if self.boxes[i].frame == frm {
                            let mut coll = self.boxes[i].coll.clone();
                            self.dyn_insert(&mut coll);
                            self.boxes[i].coll = coll;
                            break;
                        }
                    }
                }
            }
        } else {
            self.box_placement_add(frm, BOXID_NONE);
        }
    }

    // ========================================================================
    // Assigned Function 4: C_game::BoxPlacementGetEnemyDest (0x005b4010)
    // ========================================================================

    /// Port of `C_game::BoxPlacementGetEnemyDest` (VA `0x005b4010`, `game.cpp:5343`).
    ///
    /// If the human is carrying a box, returns the last destination matching `id`.
    /// Otherwise picks the box of `id` minimizing `2 * dist_sq + (10.0 - pos.y)^2`
    /// (preferring nearby and higher boxes).
    pub fn box_placement_get_enemy_dest(
        &self,
        human_has_box: bool,
        human_world_pos: Vec3,
        id: i32,
    ) -> Option<FrameId> {
        if human_has_box {
            for i in (0..self.box_dests.len()).rev() {
                if self.box_dests[i].id == id {
                    return Some(self.box_dests[i].frame);
                }
            }
            return None;
        }
        let human_pos = human_world_pos.sanitized();
        let mut found: Option<FrameId> = None;
        let mut best = f32::MAX;
        for i in (0..self.boxes.len()).rev() {
            if self.boxes[i].id != id {
                continue;
            }
            let Some(pos) = self.frames.get(&self.boxes[i].frame).map(|f| f.world_pos()) else {
                continue;
            };
            let h = 10.0 - pos.y;
            let d = pos.sub_vec(human_pos);
            let sq = d.square();
            let dist = sq + h * h + sq;
            if dist.is_finite() && dist < best {
                best = dist;
                found = Some(self.boxes[i].frame);
            }
        }
        found
    }

    // ========================================================================
    // Assigned Function 5: C_game::BoxPlacement_GetBox (0x005b4190)
    // ========================================================================

    /// Port of `C_game::BoxPlacement_GetBox` (VA `0x005b4190`, `game.cpp:5377`).
    ///
    /// Returns the number of placed boxes matching `id`.
    pub fn box_placement_get_box(&self, id: i32) -> i32 {
        let mut count: i32 = 0;
        for i in (0..self.boxes.len()).rev() {
            if self.boxes[i].id == id {
                count = count.saturating_add(1);
            }
        }
        count
    }

    // ========================================================================
    // Assigned Function 6: C_game::BoxPlacement_GetBoxDest (0x005b41d0)
    // ========================================================================

    /// Port of `C_game::BoxPlacement_GetBoxDest` (VA `0x005b41d0`, `game.cpp:5387`).
    ///
    /// Returns the number of box destinations matching `id`.
    pub fn box_placement_get_box_dest(&self, id: i32) -> i32 {
        let mut count: i32 = 0;
        for i in (0..self.box_dests.len()).rev() {
            if self.box_dests[i].id == id {
                count = count.saturating_add(1);
            }
        }
        count
    }

    // ========================================================================
    // Assigned Function 7: C_game::BoxPlacement_MoveBoxToDest (0x005b4210)
    // ========================================================================

    /// Port of `C_game::BoxPlacement_MoveBoxToDest` (VA `0x005b4210`, `game.cpp:5399`).
    ///
    /// Finds the first box of `id` (reverse scan without break) and the last
    /// destination of `id` (forward scan without break), then executes the full
    /// pickup/drop sequence and re-positions the player's drop prompt.
    pub fn box_placement_move_box_to_dest(&mut self, id: i32) -> bool {
        let mut selected_box: Option<FrameId> = None;
        for i in (0..self.boxes.len()).rev() {
            if self.boxes[i].id == id {
                selected_box = Some(self.boxes[i].frame);
            }
        }
        let mut selected_dest: Option<FrameId> = None;
        for j in 0..self.box_dests.len() {
            if self.box_dests[j].id == id {
                selected_dest = Some(self.box_dests[j].frame);
            }
        }
        if let (Some(box_frm), Some(dest_frm)) = (selected_box, selected_dest) {
            self.box_placement_dest_set_ou(true, box_frm);
            self.box_placement_del(box_frm);
            self.box_placement_recompile();
            self.box_placement_get_next_dest(Some(box_frm), Some(dest_frm));
            self.box_placement_dest_set_ou(false, box_frm);
            self.box_placement_repose_dest_player();
            true
        } else {
            false
        }
    }

    // ========================================================================
    // Assigned Function 8: C_game::BoxRecompileBoxForCar (0x005b42e0)
    // ========================================================================

    /// Port of `C_game::BoxRecompileBoxForCar` (VA `0x005b42e0`, `game.cpp:5423`).
    ///
    /// Enables or disables pickup and dynamic collisions for all boxes whose
    /// ancestor chain includes `car`'s root frame, then calls `BoxPlacementRecompile`.
    pub fn box_recompile_box_for_car(&mut self, car: Option<ActorId>, on: bool) {
        let Some(car_id) = car else {
            return;
        };
        let Some(car_frame) = self.cars.get(&car_id).map(|c| c.frame) else {
            return;
        };
        if let Some(c) = self.cars.get_mut(&car_id) {
            c.special_dynamic_colls = on;
        }
        let len = self.boxes.len();
        if on {
            for i in (0..len).rev() {
                let box_frm = self.boxes[i].frame;
                if self.frame_has_ancestor(box_frm, car_frame) {
                    self.boxes[i].on = true;
                    if let Some(f) = self.frames.get(&box_frm) {
                        let vol = f.hr_bound_volume;
                        let wm = f.world_matrix;
                        let (inv, _) = wm.inverse();
                        let mut coll = self.boxes[i].coll.clone();
                        coll.bsphere.pos = vol.bsphere.pos.transform(&wm);
                        coll.matrix = wm;
                        coll.inv_matrix = inv;
                        self.dyn_insert(&mut coll);
                        self.boxes[i].coll = coll;
                    }
                }
            }
        } else {
            for i in (0..len).rev() {
                let box_frm = self.boxes[i].frame;
                if self.frame_has_ancestor(box_frm, car_frame) {
                    self.boxes[i].on = false;
                    let mut coll = self.boxes[i].coll.clone();
                    self.dyn_erase(&mut coll);
                    self.boxes[i].coll = coll;
                }
            }
        }
        self.box_placement_recompile();
    }

    fn frame_has_ancestor(&self, start: FrameId, target: FrameId) -> bool {
        let mut cursor = Some(start);
        for _ in 0..MAX_TREE_DEPTH {
            let Some(fid) = cursor else {
                return false;
            };
            if fid == target {
                return true;
            }
            cursor = self.frames.get(&fid).and_then(|f| f.parent);
        }
        false
    }

    // ========================================================================
    // Assigned Function 9: C_game::BoxPlacementPoPiciNaZkurvenemAute (0x005b44e0)
    // ========================================================================

    /// Port of `C_game::BoxPlacementPoPiciNaZkurvenemAute` (VA `0x005b44e0`, `game.cpp:5462`).
    ///
    /// Counts how many boxes with `id` are attached somewhere under `car`.
    pub fn box_placement_count_on_car(&self, car: ActorId, id: i32) -> i32 {
        let mut count: i32 = 0;
        for i in (0..self.boxes.len()).rev() {
            if self.boxes[i].id != id {
                continue;
            }
            let mut cursor = Some(self.boxes[i].frame);
            for _ in 0..MAX_TREE_DEPTH {
                let Some(fid) = cursor else {
                    break;
                };
                let Some(f) = self.frames.get(&fid) else {
                    break;
                };
                if f.actor == Some(car) {
                    count = count.saturating_add(1);
                    break;
                }
                cursor = f.parent;
            }
        }
        count
    }

    // ========================================================================
    // Assigned Function 10: C_game::SaveGameGetSize (0x005b47d0)
    // ========================================================================

    /// Port of `C_game::SaveGameGetSize` (VA `0x005b47d0`, `game.cpp:5521`).
    ///
    /// Computes the byte budget of `C_game`'s savegame record: the 67-byte
    /// `S_game_savegame` header, `sledovacka`, stacks, optional full `i_shows`
    /// and fades (matching the original's `+ 1` per show name and full
    /// `i_shows.len() * 25` sizing), and `using_object`.
    pub fn save_game_get_size(&self, full: bool) -> u32 {
        let mut size: usize =
            GAME_SAVEGAME_HEADER_SIZE.saturating_add(self.sledovacka.save_game_get_size() as usize);
        size = size.saturating_add(self.character_stack.len().saturating_mul(4));
        for inv in &self.inventory_stack {
            size = size.saturating_add(inv.save_game_get_size() as usize);
        }
        size = size.saturating_add(self.float_stack.len().saturating_mul(4));
        if full {
            size = size.saturating_add(self.i_show_fades.len().saturating_mul(ISHOW_FADE_SIZE));
            size = size.saturating_add(self.i_shows.len().saturating_mul(ISHOW_SAVEGAME_SIZE));
            for i in (0..self.i_shows.len()).rev() {
                if (self.i_shows[i].flags & ISHOWF_CITY_MUSIC) == 0 {
                    if let Some(ref name) = self.i_shows[i].name {
                        size = size.saturating_add(name.len().saturating_add(1));
                    }
                }
            }
        }
        size = size.saturating_add(self.using_object.save_game_get_size() as usize);
        u32::try_from(size).unwrap_or(u32::MAX)
    }

    // ========================================================================
    // Assigned Function 11: C_game::SaveGameSave (0x005b4920)
    // ========================================================================

    /// Port of `C_game::SaveGameSave` (VA `0x005b4920`, `game.cpp:5544`).
    ///
    /// Serializes `C_game`'s packed binary save record into a staged buffer and
    /// appends it to `out` atomically. Returns `false` (leaving `out` untouched)
    /// if `sledovacka.save_game_save` fails.
    pub fn save_game_save(&self, out: &mut Vec<u8>, full: bool) -> bool {
        let mut staged = Vec::with_capacity(self.save_game_get_size(full) as usize);

        let num_inventories = i32::try_from(self.inventory_stack.len()).unwrap_or(i32::MAX);
        let num_characters = i32::try_from(self.character_stack.len()).unwrap_or(i32::MAX);
        let num_floats = i32::try_from(self.float_stack.len()).unwrap_or(i32::MAX);
        let (num_i_show_fades, next_i_show_id, city_music, city_music_old) = if full {
            (
                i32::try_from(self.i_show_fades.len()).unwrap_or(i32::MAX),
                self.next_i_show_id,
                self.city_music,
                self.city_music_old,
            )
        } else {
            (0, 0, -1, -1)
        };

        // Packed 0x43-byte S_game_savegame header
        staged.push(GAME_SAVEGAME_VERSION); // 0x00
        staged.extend_from_slice(&self.game_time.to_le_bytes()); // 0x01
        staged.extend_from_slice(&self.game_frames.to_le_bytes()); // 0x05
        staged.extend_from_slice(&self.mission_number.to_le_bytes()); // 0x09
        staged.push(u8::from((self.hud.show_flags & INDF_TIMER) != 0)); // 0x0d
        staged.extend_from_slice(&self.hud.timer_interval.to_le_bytes()); // 0x0e
        staged.extend_from_slice(&self.hud.timer_hour.to_le_bytes()); // 0x12
        staged.extend_from_slice(&self.hud.timer_minute.to_le_bytes()); // 0x16
        staged.extend_from_slice(&self.hud.timer_second.to_le_bytes()); // 0x1a
        staged.extend_from_slice(&num_inventories.to_le_bytes()); // 0x1e
        staged.extend_from_slice(&num_characters.to_le_bytes()); // 0x22
        staged.extend_from_slice(&num_floats.to_le_bytes()); // 0x26
        let num_i_shows_offset = staged.len(); // 0x2a
        staged.extend_from_slice(&0i32.to_le_bytes()); // 0x2a (patched below)
        staged.extend_from_slice(&num_i_show_fades.to_le_bytes()); // 0x2e
        staged.extend_from_slice(&next_i_show_id.to_le_bytes()); // 0x32
        staged.extend_from_slice(&city_music.to_le_bytes()); // 0x36
        staged.extend_from_slice(&city_music_old.to_le_bytes()); // 0x3a
        staged.push(u8::from(self.score_on)); // 0x3e
        staged.extend_from_slice(&self.score.to_le_bytes()); // 0x3f
        debug_assert_eq!(staged.len(), GAME_SAVEGAME_HEADER_SIZE);

        if !self.sledovacka.save_game_save(&mut staged) {
            return false;
        }

        if full {
            let mut written_shows: i32 = 0;
            for show in &self.i_shows {
                if (show.flags & ISHOWF_CITY_MUSIC) != 0 {
                    continue;
                }
                written_shows = written_shows.saturating_add(1);
                let mut playing = false;
                let mut pos: u32 = 0;
                let pos_high: i32 = 0;
                let mut vol: f32 = 1.0;
                if show.has_show {
                    playing = show.event == 0;
                    if playing {
                        if self.music_volume.is_finite() && self.music_volume > 0.01 {
                            let rel = sanitize_f32(show.applied_volume, 0.0) / self.music_volume;
                            vol = if rel.is_finite() { rel.min(1.0) } else { 0.0 };
                        } else {
                            vol = 0.0;
                        }
                        pos = show.current_pos;
                    }
                }
                let name_bytes = show.name.as_deref().map(str::as_bytes).unwrap_or(&[]);
                let name_len = u32::try_from(name_bytes.len()).unwrap_or(u32::MAX);

                // Packed 0x19-byte S_i_show_savegame
                staged.extend_from_slice(&show.id.to_le_bytes()); // 0x00
                staged.extend_from_slice(&show.flags.to_le_bytes()); // 0x04
                staged.extend_from_slice(&name_len.to_le_bytes()); // 0x08
                staged.push(u8::from(playing)); // 0x0c
                staged.extend_from_slice(&pos.to_le_bytes()); // 0x0d
                staged.extend_from_slice(&pos_high.to_le_bytes()); // 0x11
                staged.extend_from_slice(&vol.to_le_bytes()); // 0x15
                if !name_bytes.is_empty() {
                    staged.extend_from_slice(name_bytes);
                }
            }
            // Patch num_i_shows at header offset 0x2a
            let count_bytes = written_shows.to_le_bytes();
            staged[num_i_shows_offset..num_i_shows_offset + 4].copy_from_slice(&count_bytes);

            for fade in &self.i_show_fades {
                fade.write_le(&mut staged);
            }
        }

        for &c in &self.character_stack {
            staged.extend_from_slice(&sanitize_f32(c, 0.0).to_le_bytes());
        }
        for inv in &self.inventory_stack {
            inv.save_game_save(&mut staged);
        }
        for &f in &self.float_stack {
            staged.extend_from_slice(&sanitize_f32(f, 0.0).to_le_bytes());
        }
        self.using_object.save_game_save(&mut staged, &self.frames);

        out.extend_from_slice(&staged);
        true
    }

    // ========================================================================
    // Assigned Function 12: C_game::SaveGameLoad (0x005b4d10)
    // ========================================================================

    /// Port of `C_game::SaveGameLoad` (VA `0x005b4d10`, `game.cpp:5650`).
    ///
    /// Deserializes `C_game`'s save record from `data[*cursor..]` with capped
    /// allocations and atomic staging: if the version mismatches or any record
    /// is truncated/malformed, returns `false` without mutating `self` or
    /// advancing `*cursor`.
    pub fn save_game_load(&mut self, data: &[u8], cursor: &mut usize) -> bool {
        let mut pos = *cursor;
        let Some(version) = read_u8(data, &mut pos) else {
            return false;
        };
        if version != GAME_SAVEGAME_VERSION {
            return false;
        }
        let (
            Some(game_time),
            Some(game_frames),
            Some(_mission_number),
            Some(timer_byte),
            Some(timer_interval),
            Some(timer_hour),
            Some(timer_minute),
            Some(timer_second),
            Some(num_inventories),
            Some(num_characters),
            Some(num_floats),
            Some(num_i_shows),
            Some(num_i_show_fades),
            Some(next_i_show_id),
            Some(city_music),
            Some(city_music_old),
            Some(score_on_byte),
            Some(score),
        ) = (
            read_i32_le(data, &mut pos),
            read_i32_le(data, &mut pos),
            read_i32_le(data, &mut pos),
            read_u8(data, &mut pos),
            read_u32_le(data, &mut pos),
            read_u32_le(data, &mut pos),
            read_u32_le(data, &mut pos),
            read_u32_le(data, &mut pos),
            read_i32_le(data, &mut pos),
            read_i32_le(data, &mut pos),
            read_i32_le(data, &mut pos),
            read_i32_le(data, &mut pos),
            read_i32_le(data, &mut pos),
            read_i32_le(data, &mut pos),
            read_i32_le(data, &mut pos),
            read_i32_le(data, &mut pos),
            read_u8(data, &mut pos),
            read_i32_le(data, &mut pos),
        )
        else {
            return false;
        };

        // Reject negative or unbounded counts before allocating anything.
        if num_inventories < 0
            || num_characters < 0
            || num_floats < 0
            || num_i_shows < 0
            || num_i_show_fades < 0
        {
            return false;
        }
        let n_inv = num_inventories as usize;
        let n_char = num_characters as usize;
        let n_float = num_floats as usize;
        let n_shows = num_i_shows as usize;
        let n_fades = num_i_show_fades as usize;
        if n_inv > MAX_DESERIALIZED_COUNT
            || n_char > MAX_DESERIALIZED_COUNT
            || n_float > MAX_DESERIALIZED_COUNT
            || n_shows > MAX_DESERIALIZED_COUNT
            || n_fades > MAX_DESERIALIZED_COUNT
        {
            return false;
        }

        let Some(staged_sledovacka) = SledovackaSaveState::save_game_load_staged(data, &mut pos)
        else {
            return false;
        };

        let Some(min_shows_bytes) = n_shows.checked_mul(ISHOW_SAVEGAME_SIZE) else {
            return false;
        };
        if data.len().saturating_sub(pos) < min_shows_bytes {
            return false;
        }
        let mut staged_shows = Vec::with_capacity(n_shows);
        let music_vol = sanitize_f32(self.music_volume, 0.0);
        for _ in 0..n_shows {
            let (
                Some(id),
                Some(flags),
                Some(name_len),
                Some(playing_byte),
                Some(stream_pos),
                Some(_pos_high),
                Some(raw_vol),
            ) = (
                read_i32_le(data, &mut pos),
                read_u32_le(data, &mut pos),
                read_u32_le(data, &mut pos),
                read_u8(data, &mut pos),
                read_u32_le(data, &mut pos),
                read_i32_le(data, &mut pos),
                read_f32_le(data, &mut pos),
            )
            else {
                return false;
            };
            let name_len_usize = name_len as usize;
            if name_len_usize > MAX_SHOW_NAME_LEN {
                return false;
            }
            let vol = sanitize_f32(raw_vol, 0.0);
            let playing = playing_byte != 0;
            let (name, is_playing, applied_pos, applied_vol) = if name_len_usize > 0 {
                let Some(end) = pos.checked_add(name_len_usize) else {
                    return false;
                };
                let Some(slice) = data.get(pos..end) else {
                    return false;
                };
                pos = end;
                let s = String::from_utf8_lossy(slice).into_owned();
                if playing {
                    (Some(s), true, stream_pos, music_vol * vol)
                } else {
                    (Some(s), false, 0, music_vol)
                }
            } else {
                (None, false, 0, music_vol)
            };
            staged_shows.push(IShowEntry {
                id,
                flags,
                name,
                volume: vol,
                has_show: true,
                event: if is_playing { 0 } else { 1 },
                playing: is_playing,
                paused: false,
                current_pos: applied_pos,
                applied_volume: applied_vol,
            });
        }

        let Some(fades_bytes) = n_fades.checked_mul(ISHOW_FADE_SIZE) else {
            return false;
        };
        if data.len().saturating_sub(pos) < fades_bytes {
            return false;
        }
        let mut staged_fades = Vec::with_capacity(n_fades);
        for _ in 0..n_fades {
            let Some(fade) = IShowFade::read_le(data, &mut pos) else {
                return false;
            };
            staged_fades.push(fade);
        }

        let Some(char_bytes) = n_char.checked_mul(4) else {
            return false;
        };
        if data.len().saturating_sub(pos) < char_bytes {
            return false;
        }
        let mut staged_chars = Vec::with_capacity(n_char);
        for _ in 0..n_char {
            let Some(v) = read_f32_le(data, &mut pos) else {
                return false;
            };
            staged_chars.push(sanitize_f32(v, 0.0));
        }

        let Some(inv_bytes) = n_inv.checked_mul(INVENTORY_SAVE_SIZE) else {
            return false;
        };
        if data.len().saturating_sub(pos) < inv_bytes {
            return false;
        }
        let mut staged_invs = Vec::with_capacity(n_inv);
        for _ in 0..n_inv {
            let Some(inv) = InventorySaveRecord::save_game_load(data, &mut pos) else {
                return false;
            };
            staged_invs.push(inv);
        }

        let Some(float_bytes) = n_float.checked_mul(4) else {
            return false;
        };
        if data.len().saturating_sub(pos) < float_bytes {
            return false;
        }
        let mut staged_floats = Vec::with_capacity(n_float);
        for _ in 0..n_float {
            let Some(v) = read_f32_le(data, &mut pos) else {
                return false;
            };
            staged_floats.push(sanitize_f32(v, 0.0));
        }

        let Some(staged_weapons) = UsingObjectManager::save_game_load_staged(data, &mut pos) else {
            return false;
        };

        // Atomic commit after all sections validate cleanly.
        self.city_music = city_music;
        self.city_music_old = city_music_old;
        self.game_time = game_time;
        self.game_frames = game_frames;
        if timer_byte != 0 {
            self.hud.show_flags |= INDF_TIMER;
            self.hud.timer_hour = timer_hour;
            self.hud.timer_minute = timer_minute;
            self.hud.timer_second = timer_second;
            self.hud.timer_interval = timer_interval;
        } else {
            self.hud.show_flags &= !INDF_TIMER;
        }
        self.sledovacka = staged_sledovacka;
        self.score_on = score_on_byte != 0;
        self.score = score;
        self.hud.bonus_count = if self.score_on {
            self.score
        } else {
            BONUS_NONE
        };
        self.i_shows = staged_shows;
        self.i_show_fades = staged_fades;
        self.next_i_show_id = next_i_show_id;
        self.character_stack = staged_chars;
        self.inventory_stack = staged_invs;
        self.float_stack = staged_floats;
        self.using_object.saved_weapons = staged_weapons;
        *cursor = pos;
        true
    }

    // ========================================================================
    // Assigned Function 13: C_game::SaveGameLoadBefore (0x005b5410)
    // ========================================================================

    /// Port of `C_game::SaveGameLoadBefore` (VA `0x005b5410`, `game.cpp:5753`).
    ///
    /// Reads only the version and `mission_number` from the savegame header
    /// without advancing the buffer cursor, storing `mission_number` and
    /// marking `keep_mission_number = true`.
    pub fn save_game_load_before(&mut self, data: &[u8]) -> bool {
        if data.len() < GAME_SAVEGAME_HEADER_SIZE {
            return false;
        }
        if data[0] != GAME_SAVEGAME_VERSION {
            return false;
        }
        let mission_number = i32::from_le_bytes([data[9], data[10], data[11], data[12]]);
        self.mission_number = mission_number;
        self.keep_mission_number = true;
        true
    }

    // ========================================================================
    // Assigned Function 14: C_game::S_hlp::cbLightness (0x005b5ad0)
    // ========================================================================

    /// Port of `C_game::S_hlp::cbLightness` (VA `0x005b5ad0`, `game.cpp:5898`).
    ///
    /// Recursively applies `lightness` to `frm` and its subtree, affecting only
    /// `FrameType::Visual` nodes whose `visual_type` is one of the five
    /// lightness-supporting types (`Object`, `LitObject`, `SingleMesh`, `Morph`,
    /// `SingleMorph`).
    pub fn cb_lightness(&mut self, frm: FrameId, lightness: f32) {
        let clean_lightness = sanitize_f32(lightness, 1.0);
        let mut visited = HashSet::new();
        self.cb_lightness_walk(frm, clean_lightness, 0, &mut visited);
    }

    fn cb_lightness_walk(
        &mut self,
        frm: FrameId,
        lightness: f32,
        depth: usize,
        visited: &mut HashSet<FrameId>,
    ) {
        if depth >= MAX_TREE_DEPTH || !visited.insert(frm) {
            return;
        }
        let children = if let Some(f) = self.frames.get_mut(&frm) {
            if f.frame_type == FrameType::Visual {
                if let Some(
                    VisualType::Object
                    | VisualType::LitObject
                    | VisualType::SingleMesh
                    | VisualType::Morph
                    | VisualType::SingleMorph,
                ) = f.visual_type
                {
                    f.lightness = lightness;
                }
            }
            f.children.clone()
        } else {
            return;
        };

        for i in (0..children.len()).rev() {
            self.cb_lightness_walk(children[i], lightness, depth + 1, visited);
        }
    }

    // ========================================================================
    // Assigned Function 15: C_game::AddShootLight (0x005b5b40)
    // ========================================================================

    /// Port of `C_game::AddShootLight` (VA `0x005b5b40`, `game.cpp:5919`).
    ///
    /// Allocates the last inactive slot (`time < 1`) in `shoot_lights`, places
    /// it at `pos` with near/far range `(range * 0.5, range)`, links it into the
    /// scene sector (registering it on the sector's light list), turns it on
    /// with random diffuse power in `[0.8, 1.2]`, and sets its duration & flags.
    pub fn add_shoot_light(
        &mut self,
        pos: Vec3,
        range: f32,
        time: i32,
        flags: u16,
    ) -> Option<usize> {
        let clean_pos = pos.sanitized();
        let clean_range = sanitize_f32(range, 0.0).max(0.0);
        let len = self.shoot_lights.len().min(NUM_SHOOT_LIGHTS);
        for i in (0..len).rev() {
            if self.shoot_lights[i].time < 1 {
                let light_frm = self.shoot_lights[i].light;
                let power = self.next_rnd() * 0.4 + 0.8;
                if let Some(f) = self.frames.get_mut(&light_frm) {
                    if let Some(ref mut l) = f.light {
                        l.near_range = clean_range * 0.5;
                        l.far_range = clean_range;
                        l.diffuse_power = power;
                    }
                }
                self.set_frame_pos(light_frm, clean_pos);
                self.update_frame(light_frm);
                self.link_frame(light_frm, None, 0);
                // SetFrameSector: link into primary sector.
                let sector_id = self.primary_sector;
                self.link_frame(light_frm, Some(sector_id), 0);
                let parent_id = self.frames.get(&light_frm).and_then(|f| f.parent);
                if let Some(pid) = parent_id {
                    if let Some(pf) = self.frames.get_mut(&pid) {
                        if pf.frame_type == FrameType::Sector
                            && !pf.sector_lights.contains(&light_frm)
                        {
                            pf.sector_lights.push(light_frm);
                        }
                    }
                }
                if let Some(f) = self.frames.get_mut(&light_frm) {
                    f.on = true;
                }
                self.shoot_lights[i].time = time;
                self.shoot_lights[i].flags = flags;
                return Some(i);
            }
        }
        None
    }

    // ========================================================================
    // Assigned Function 16: C_game::PauseAllSounds (0x005b8430)
    // ========================================================================

    /// Port of `C_game::PauseAllSounds` (VA `0x005b8430`, `game.cpp:6581`).
    ///
    /// Clears previous pause lists, pauses dubbing, walks primary and backdrop
    /// sectors via [`Self::cb_pause_sounds`], and pauses every active video/music
    /// stream (`event == 0`), recording its ID in `paused_i_shows`.
    pub fn pause_all_sounds(&mut self) {
        self.stop_sounds.clear();
        self.paused_i_shows.clear();
        self.dabing_paused = true;
        let primary = self.primary_sector;
        let backdrop = self.backdrop_sector;
        self.cb_pause_sounds(primary);
        self.cb_pause_sounds(backdrop);
        for i in (0..self.i_shows.len()).rev() {
            if self.i_shows[i].has_show && self.i_shows[i].event == 0 {
                self.paused_i_shows.push(self.i_shows[i].id);
                self.i_shows[i].paused = true;
                self.i_shows[i].playing = false;
            }
        }
    }

    // ========================================================================
    // Assigned Function 17: C_game::S_hlp::cbPauseSounds (0x005b8540)
    // ========================================================================

    /// Port of `C_game::S_hlp::cbPauseSounds` (VA `0x005b8540`, `game.cpp:6601`).
    ///
    /// Recursively traverses children of `frm`, saving every playing
    /// `FrameType::Sound` node into `stop_sounds` and stopping it.
    pub fn cb_pause_sounds(&mut self, frm: FrameId) {
        let mut visited = HashSet::new();
        self.cb_pause_sounds_walk(frm, 0, &mut visited);
    }

    fn cb_pause_sounds_walk(&mut self, frm: FrameId, depth: usize, visited: &mut HashSet<FrameId>) {
        if depth >= MAX_TREE_DEPTH || !visited.insert(frm) {
            return;
        }
        let children = match self.frames.get(&frm) {
            Some(f) => f.children.clone(),
            None => return,
        };
        for child_id in children {
            let has_grandchildren = if let Some(child) = self.frames.get_mut(&child_id) {
                if child.frame_type == FrameType::Sound {
                    if let Some(ref mut snd) = child.sound {
                        if snd.is_playing {
                            self.stop_sounds.push(StopSoundEntry {
                                sound: child_id,
                                time: snd.curr_time,
                                volume: snd.volume,
                                volume_out: snd.volume_out,
                                loop_flag: snd.loop_flag,
                            });
                            child.on = false;
                            snd.is_playing = false;
                        }
                    }
                }
                !child.children.is_empty()
            } else {
                false
            };
            if has_grandchildren {
                self.cb_pause_sounds_walk(child_id, depth + 1, visited);
            }
        }
    }

    // ========================================================================
    // Assigned Function 18: C_game::PlayAllSounds (0x005b85f0)
    // ========================================================================

    /// Port of `C_game::PlayAllSounds` (VA `0x005b85f0`, `game.cpp:6624`).
    ///
    /// Restores every sound recorded in `stop_sounds` (loop, volume, out-volume,
    /// playing state, playback position, update + force-update), optionally
    /// resumes paused `i_shows` when `i_shows_too` is true, clears both lists,
    /// and unpauses dubbing.
    pub fn play_all_sounds(&mut self, i_shows_too: bool) {
        for i in (0..self.stop_sounds.len()).rev() {
            let entry = self.stop_sounds[i];
            if let Some(f) = self.frames.get_mut(&entry.sound) {
                f.on = true;
                if let Some(ref mut snd) = f.sound {
                    snd.loop_flag = entry.loop_flag;
                    snd.volume = entry.volume;
                    snd.volume_out = entry.volume_out;
                    snd.is_playing = true;
                    snd.curr_time = entry.time;
                    snd.force_update_count = snd.force_update_count.saturating_add(1);
                }
            }
            self.update_frame(entry.sound);
        }
        if i_shows_too {
            for j in (0..self.paused_i_shows.len()).rev() {
                let target_id = self.paused_i_shows[j];
                if let Some(show) = self.i_shows.iter_mut().find(|s| s.id == target_id) {
                    if show.has_show {
                        show.playing = true;
                        show.paused = false;
                    }
                }
            }
        }
        self.stop_sounds.clear();
        self.paused_i_shows.clear();
        self.dabing_paused = false;
    }

    // ========================================================================
    // Assigned Function 19: C_game::ScratchAdd (0x005b8780)
    // ========================================================================

    /// Port of `C_game::ScratchAdd` (VA `0x005b8780`, `game.cpp:6658`).
    ///
    /// Projects a scratch decal onto a car's `I3D_VISUAL_OBJECT` frame for
    /// eligible deformation zones (excluding bumper, glass, mirror, light, and
    /// license plate `SPZ`). Releases the scratch back if projection clips zero
    /// faces.
    pub fn scratch_add(
        &mut self,
        car: Option<ActorId>,
        frm: Option<FrameId>,
        part_type: u32,
        pos: Vec3,
        force: Vec3,
    ) -> Option<usize> {
        let (Some(car_id), Some(frm_id)) = (car, frm) else {
            return None;
        };
        let (is_valid_visual, old_mode) = {
            let f = self.frames.get(&frm_id)?;
            (
                f.frame_type == FrameType::Visual && f.visual_type == Some(VisualType::Object),
                f.projector_mode,
            )
        };
        if !is_valid_visual {
            return None;
        }
        if matches!(
            part_type,
            DEFZONE_BUMPER | DEFZONE_GLASS | DEFZONE_MIRROR | DEFZONE_LIGHT | DEFZONE_SPZ
        ) {
            return None;
        }
        let clean_pos = pos.sanitized();
        let clean_force = force.sanitized();

        let idx_i32 = self.scratch_get_free_idx(car_id, frm_id, clean_pos);
        if idx_i32 < 0 {
            return None;
        }
        let idx = idx_i32 as usize;
        let proj_frm = self.scratches.get(idx).and_then(|s| s.frame)?;
        if self.scratches[idx].car_frame.is_some() {
            self.link_frame(proj_frm, None, 0);
        }
        self.scratches[idx].car = Some(car_id);
        self.scratches[idx].car_frame = Some(frm_id);

        if let Some(f) = self.frames.get_mut(&frm_id) {
            f.projector_mode = ShadowMode::Mode1;
        }
        self.scratch_recompile(car_id, frm_id);

        if let Some(pf) = self.frames.get_mut(&proj_frm) {
            pf.on = true;
        }
        self.set_frame_pos(proj_frm, clean_pos);

        let (veh_pos, vel, mass) = self
            .cars
            .get(&car_id)
            .map(|c| (c.vehicle_pos, c.velocity, c.mass))
            .unwrap_or((Vec3::ZERO, Vec3::ZERO, 1000.0));
        let dir = veh_pos.sub_vec(clean_pos);
        if vel.square() < 0.1 {
            let roll = self.next_rnd() * (2.0 * PI);
            self.set_frame_dir(proj_frm, dir, roll);
        } else {
            self.set_frame_dir1(proj_frm, dir, vel);
        }

        let mut scale = clean_force.magnitude();
        if mass.is_finite() && mass > 1.0 {
            scale /= mass;
        }
        scale /= 55.0;
        scale = sanitize_f32(scale, 0.2).clamp(0.2, 1.0);

        self.set_frame_scale(proj_frm, Vec3::new(scale, scale, 1.0));
        self.update_frame(proj_frm);
        self.link_frame(proj_frm, Some(frm_id), I3DLINK_UPDMATRIX);

        let tex = self
            .track_textures
            .get(TRACK_TEXTURE_SCRATCH)
            .copied()
            .flatten();
        let hits = self.scratches[idx].hits.clamp(0, 5);
        let alpha = (hits as f32) * 0.1 + 0.3;
        let light = sanitize_f32(self.scene_ambient_lightness, 1.0);
        let color = Vec3::new(light, light, light);

        if let Some(pf) = self.frames.get_mut(&proj_frm) {
            let proj = pf
                .projector
                .get_or_insert_with(ProjectorFrameState::default);
            proj.mode = ProjectorMode::Blend;
            proj.orthogonal = true;
            proj.texture = tex;
            proj.alpha = alpha;
            proj.color = color;
        }

        let total_faces = self.make_projection(proj_frm, PROJF_NO_CHILDREN, frm_id);
        let result = if total_faces == 0 {
            self.scratches[idx].car = None;
            self.scratches[idx].car_frame = None;
            if let Some(pf) = self.frames.get_mut(&proj_frm) {
                pf.on = false;
            }
            self.link_frame(proj_frm, None, 0);
            None
        } else {
            Some(idx)
        };

        if let Some(f) = self.frames.get_mut(&frm_id) {
            f.projector_mode = old_mode;
        }
        result
    }

    fn make_projection(&mut self, proj_frm: FrameId, flags: u32, target_frm: FrameId) -> i32 {
        let (faces, faces_t) = match self.frames.get(&target_frm) {
            Some(tf) if tf.projector_mode != ShadowMode::Mode0 => {
                (tf.receiver_faces.max(0), tf.receiver_faces_t.max(0))
            }
            _ => (0, 0),
        };
        if let Some(pf) = self.frames.get_mut(&proj_frm) {
            let proj = pf
                .projector
                .get_or_insert_with(ProjectorFrameState::default);
            proj.num_faces = faces;
            proj.num_faces_t = faces_t;
            proj.last_projection_flags = flags;
            proj.last_projection_target = Some(target_frm);
            proj.projection_count = proj.projection_count.saturating_add(1);
        }
        faces.saturating_add(faces_t)
    }

    // ========================================================================
    // Assigned Function 20: C_game::ScratchRecompile (0x005b8bb0)
    // ========================================================================

    /// Port of `C_game::ScratchRecompile` (VA `0x005b8bb0`, `game.cpp:6725`).
    ///
    /// Re-projects every scratch on `car` targeting `frm`, temporarily forcing
    /// `frm`'s projector mode to `ShadowMode::Mode1` around each projection.
    pub fn scratch_recompile(&mut self, car: ActorId, frm: FrameId) {
        let len = self.scratches.len().min(MAX_SCRATCHES);
        for i in (0..len).rev() {
            if self.scratches[i].car == Some(car) && self.scratches[i].car_frame == Some(frm) {
                let Some(proj_frm) = self.scratches[i].frame else {
                    continue;
                };
                let Some(old_mode) = self.frames.get(&frm).map(|f| f.projector_mode) else {
                    continue;
                };
                if let Some(f) = self.frames.get_mut(&frm) {
                    f.projector_mode = ShadowMode::Mode1;
                }
                self.make_projection(proj_frm, PROJF_NO_CHILDREN, frm);
                if let Some(f) = self.frames.get_mut(&frm) {
                    f.projector_mode = old_mode;
                }
            }
        }
    }

    // ========================================================================
    // Assigned Function 21: C_game::ScratchDeleteFromCar (0x005b8c20)
    // ========================================================================

    /// Port of `C_game::ScratchDeleteFromCar` (VA `0x005b8c20`, `game.cpp:6745`).
    ///
    /// Unlinks and hides all scratch projectors belonging to `car` while leaving
    /// `car` assigned until another hit reclaims the slots (matching original).
    pub fn scratch_delete_from_car(&mut self, car: ActorId) {
        let len = self.scratches.len().min(MAX_SCRATCHES);
        for i in (0..len).rev() {
            if self.scratches[i].car == Some(car) {
                if let Some(proj_frm) = self.scratches[i].frame {
                    self.link_frame(proj_frm, None, 0);
                    if let Some(pf) = self.frames.get_mut(&proj_frm) {
                        pf.on = false;
                    }
                }
            }
        }
    }

    // ========================================================================
    // Assigned Function 22: C_game::ScratchGetFreeIdx (0x005b8c60)
    // ========================================================================

    /// Port of `C_game::ScratchGetFreeIdx` (VA `0x005b8c60`, `game.cpp:6761`).
    ///
    /// 1. If 3 scratches on `(car, frm)` already lie within 0.4 m (`sq < 0.16`),
    ///    reuses the least-hit of those 3 and increments its `hits`.
    /// 2. Otherwise returns the last unassigned scratch slot with `hits = 0`.
    /// 3. Otherwise evicts the farthest scratch belonging to another car beyond
    ///    5 m (`sq > 25.0`) from the active camera, resetting `hits = 0`, or
    ///    returns `-1` if none qualifies (guarding the original's `-1` index).
    pub fn scratch_get_free_idx(&mut self, car: ActorId, frm: FrameId, pos: Vec3) -> i32 {
        let clean_pos = pos.sanitized();
        let len = self.scratches.len().min(MAX_SCRATCHES);
        let mut near_idx = [0usize; 3];
        let mut num_near = 0usize;

        for i in (0..len).rev() {
            if self.scratches[i].car == Some(car) && self.scratches[i].car_frame == Some(frm) {
                let Some(proj_pos) = self.scratches[i]
                    .frame
                    .and_then(|fid| self.frames.get(&fid))
                    .map(|f| f.world_pos())
                else {
                    continue;
                };
                if clean_pos.sub_vec(proj_pos).square() < 0.16 {
                    near_idx[num_near] = i;
                    num_near += 1;
                    if num_near > 2 {
                        let mut m = 0usize;
                        if self.scratches[near_idx[1]].hits < self.scratches[near_idx[m]].hits {
                            m = 1;
                        }
                        if self.scratches[near_idx[2]].hits < self.scratches[near_idx[m]].hits {
                            m = 2;
                        }
                        let chosen = near_idx[m];
                        self.scratches[chosen].hits = self.scratches[chosen].hits.saturating_add(1);
                        return chosen as i32;
                    }
                }
            }
        }

        for i in (0..len).rev() {
            if self.scratches[i].car.is_none() {
                self.scratches[i].hits = 0;
                return i as i32;
            }
        }

        let mut best: i32 = -1;
        let mut best_dist: f32 = 5.0 * 5.0;
        let cam_pos = self.active_camera_pos.sanitized();
        for i in (0..len).rev() {
            if self.scratches[i].car == Some(car) {
                continue;
            }
            let Some(proj_pos) = self.scratches[i]
                .frame
                .and_then(|fid| self.frames.get(&fid))
                .map(|f| f.world_pos())
            else {
                continue;
            };
            let dist = cam_pos.sub_vec(proj_pos).square();
            if dist.is_finite() && dist > best_dist {
                best_dist = dist;
                best = i as i32;
            }
        }
        if best >= 0 {
            self.scratches[best as usize].hits = 0;
        }
        best
    }

    // ========================================================================
    // Assigned Function 23: C_game::DelDeadHumanForTick (0x005b9850)
    // ========================================================================

    /// Port of `C_game::DelDeadHumanForTick` (VA `0x005b9850`, `game.cpp:6982`).
    ///
    /// Removes `human` from `dead_humans` by swap-removing the last matching
    /// entry.
    pub fn del_dead_human_for_tick(&mut self, human: ActorId) -> bool {
        for i in (0..self.dead_humans.len()).rev() {
            if self.dead_humans[i] == human {
                self.dead_humans.swap_remove(i);
                return true;
            }
        }
        false
    }

    // ========================================================================
    // Assigned Function 24: C_game::AddHydrant (0x005b9b90)
    // ========================================================================

    /// Port of `C_game::AddHydrant` (VA `0x005b9b90`, `game.cpp:7044`).
    ///
    /// Spawns a spraying hydrant particle (`PARTICLE_HYDRANT = 0x57`) and
    /// looping sound (`SOUND_HYDRANT = 0x147`) at `frm`'s world position when
    /// `particles_option >= OPTION_HIGH` and `frm` is within 150 m of the
    /// active camera.
    pub fn add_hydrant(&mut self, frm: FrameId) -> bool {
        if self.particles_option < OPTION_HIGH {
            return false;
        }
        let Some(h_pos) = self.frames.get(&frm).map(|f| f.world_pos()) else {
            return false;
        };
        let cam_pos = self.active_camera_pos.sanitized();
        let dist_sq = cam_pos.sub_vec(h_pos).square();
        if !dist_sq.is_finite() || dist_sq > 150.0 * 150.0 {
            return false;
        }

        let particle_id = self.next_particle_id;
        self.next_particle_id = self.next_particle_id.saturating_add(1);
        self.spawned_particles.push(ParticleSpawn {
            id: particle_id,
            kind: PARTICLE_HYDRANT,
            pos: h_pos,
            dir: Vec3::UNIT_Z,
            flags: 0,
            frame: None,
        });

        let snd_frm = self.create_frame(FrameType::Sound);
        if let Some(f) = self.frames.get_mut(&snd_frm) {
            if let Some(ref mut snd) = f.sound {
                snd.sound_table_id = Some(SOUND_HYDRANT);
                snd.loop_flag = true;
                snd.is_playing = true;
            }
            f.on = true;
        }
        self.set_frame_pos(snd_frm, h_pos);
        self.update_frame(snd_frm);

        self.hydrants.push(HydrantEntry {
            particle: particle_id,
            blocked: false,
            pos: h_pos,
            frame: Some(snd_frm),
        });
        true
    }

    // ========================================================================
    // Assigned Function 25: C_game::InterCity_GameInit (0x005bab80)
    // ========================================================================

    /// Port of `C_game::InterCity_GameInit` (VA `0x005bab80`, `game.cpp:7372`).
    ///
    /// Creates the city-exit collision barriers when the city base cache is open:
    /// 9 base OBB triggers, plus 4 additional triggers in mission `"mise16-mesto"`
    /// (case-insensitive, matching `_stricmp`).
    pub fn inter_city_game_init(&mut self, base_cache_open: bool, mission_name: &str) {
        let old_boxes = std::mem::take(&mut self.inter_city_boxes);
        for mut existing in old_boxes {
            self.dyn_erase(&mut existing.coll);
        }
        self.num_inter_city = 0;
        if !base_cache_open {
            return;
        }
        let is_mise16_mesto = mission_name.eq_ignore_ascii_case("mise16-mesto");

        let base_specs = [
            InterCityBoxSpec {
                pos: Vec3::new(561.601, -0.364, 13.733),
                axis: Vec3::new(-0.061, -0.991, -0.12),
                angle_deg: 65.83,
                scale: Vec3::new(22.15, 2.955, 0.358),
            },
            InterCityBoxSpec {
                pos: Vec3::new(-764.324, 5.911, 466.544),
                axis: Vec3::new(0.0, -1.0, 0.0),
                angle_deg: 179.445,
                scale: Vec3::new(1.604, 3.066, 0.347),
            },
            InterCityBoxSpec {
                pos: Vec3::new(-775.669, 5.664, 466.665),
                axis: Vec3::new(0.0, -1.0, 0.0),
                angle_deg: 177.698,
                scale: Vec3::new(3.134, 3.642, 0.158),
            },
            InterCityBoxSpec {
                pos: Vec3::new(-780.123, 5.041, 466.292),
                axis: Vec3::new(0.0, -1.0, 0.0),
                angle_deg: 179.445,
                scale: Vec3::new(3.138, 3.066, 0.347),
            },
            InterCityBoxSpec {
                pos: Vec3::new(-742.653, 5.641, 467.539),
                axis: Vec3::new(0.007, 0.969, 0.246),
                angle_deg: 179.66,
                scale: Vec3::new(1.546, 1.0, 2.371),
            },
            InterCityBoxSpec {
                pos: Vec3::new(-735.396, 5.641, 462.545),
                axis: Vec3::new(0.245, 0.942, 0.23),
                angle_deg: 94.16,
                scale: Vec3::new(1.546, 1.0, 2.371),
            },
            InterCityBoxSpec {
                pos: Vec3::new(-735.561, 5.715, 450.99),
                axis: Vec3::new(0.185, 0.968, 0.17),
                angle_deg: 92.645,
                scale: Vec3::new(2.127, 1.0, 2.371),
            },
            InterCityBoxSpec {
                pos: Vec3::new(-735.349, 6.378, 450.0),
                axis: Vec3::new(0.185, 0.968, 0.17),
                angle_deg: 92.645,
                scale: Vec3::new(0.28, 1.0, 2.371),
            },
            InterCityBoxSpec {
                pos: Vec3::new(-735.319, 6.378, 451.956),
                axis: Vec3::new(0.185, 0.968, 0.17),
                angle_deg: 92.645,
                scale: Vec3::new(0.28, 1.0, 2.371),
            },
        ];

        for spec in base_specs {
            self.add_inter_city_box(spec);
        }

        if is_mise16_mesto {
            let mise16_specs = [
                InterCityBoxSpec {
                    pos: Vec3::new(-338.627, 14.89, 188.401),
                    axis: Vec3::new(0.0, -1.0, 0.0),
                    angle_deg: 90.0,
                    scale: Vec3::new(1.036, 5.0, 12.43),
                },
                InterCityBoxSpec {
                    pos: Vec3::new(-351.433, 13.947, 188.491),
                    axis: Vec3::new(0.0, -1.0, 0.0),
                    angle_deg: 90.0,
                    scale: Vec3::new(1.0, 5.0, 13.34),
                },
                InterCityBoxSpec {
                    pos: Vec3::new(-351.433, 14.919, 153.997),
                    axis: Vec3::new(0.0, -1.0, 0.0),
                    angle_deg: 90.0,
                    scale: Vec3::new(1.0, 5.0, 13.34),
                },
                InterCityBoxSpec {
                    pos: Vec3::new(-338.627, 15.861, 153.906),
                    axis: Vec3::new(0.0, -1.0, 0.0),
                    angle_deg: 90.0,
                    scale: Vec3::new(1.036, 5.0, 12.43),
                },
            ];
            for spec in mise16_specs {
                self.add_inter_city_box(spec);
            }
        }

        self.num_inter_city = self.inter_city_boxes.len();
    }

    /// Helper mirror of `AddInterCityBox` (`game.cpp:7331`).
    fn add_inter_city_box(&mut self, spec: InterCityBoxSpec) {
        let frm = self.create_frame(FrameType::Dummy);
        let unit_bb = BBox {
            min: Vec3::new(-0.5, -0.5, -0.5),
            max: Vec3::new(0.5, 0.5, 0.5),
        };
        if let Some(f) = self.frames.get_mut(&frm) {
            f.dummy_bbox = unit_bb;
        }
        self.set_frame_pos(frm, spec.pos);
        let q = Quat::from_axis_angle(spec.axis, spec.angle_deg * PI / 180.0);
        self.set_frame_rot(frm, q);
        self.set_frame_scale(frm, spec.scale);
        self.update_frame(frm);

        let (world_pos, world_scale, world_rot) = {
            let f = &self.frames[&frm];
            (f.world_pos(), f.world_scale(), f.world_rot())
        };
        let base_radius = unit_bb.max.sub_vec(unit_bb.min).magnitude() * 0.5;
        let radius = base_radius * (world_scale.magnitude() * 0.5);
        let scaled_bb = BBox {
            min: unit_bb.min.mul_comp(world_scale),
            max: unit_bb.max.mul_comp(world_scale),
        };
        let mut mat = world_rot.rotation_matrix();
        mat.set_row(3, world_pos);
        let (inv_mat, _) = mat.inverse();

        let mut coll = DynamicCollObject {
            coll_id: 0,
            coll_type: DYNCOLL_OBB,
            frame: None,
            flags: DYNCOLLF_TRIGGER,
            bsphere: BSphere {
                pos: world_pos,
                radius,
            },
            bbox: scaled_bb,
            matrix: mat,
            inv_matrix: inv_mat,
            owner: None,
            inserted: false,
        };
        self.dyn_insert(&mut coll);

        self.inter_city_boxes.push(InterCityBox {
            frame: frm,
            coll,
            matrix: mat,
            inv_matrix: inv_mat,
        });
    }
}

// ============================================================================
// Unit Tests
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;

    fn approx(a: f32, b: f32) -> bool {
        (a - b).abs() < 1e-3
    }

    fn approx_vec3(a: Vec3, b: Vec3) -> bool {
        approx(a.x, b.x) && approx(a.y, b.y) && approx(a.z, b.z)
    }

    #[test]
    fn box_placement_save_get_start_and_restore_info() {
        let mut world = GameMissionWorld::new();
        let parent = world.create_frame(FrameType::Dummy);
        world.set_frame_pos(parent, Vec3::new(10.0, 2.0, -5.0));
        world.update_frame(parent);

        let box_frm = world.create_frame(FrameType::Visual);
        world.set_frame_pos(box_frm, Vec3::new(1.0, 3.0, 4.0));
        world.set_frame_dir(box_frm, Vec3::new(0.0, 0.0, 1.0), 0.0);
        world.link_frame(box_frm, Some(parent), 0);

        world.box_placement_save_info(box_frm);
        let start = world.box_placement_get_start_point(box_frm).unwrap();
        assert!(approx_vec3(start, Vec3::new(11.0, 5.0, -1.0)));

        // Move box away and detach it.
        world.link_frame(box_frm, None, 0);
        world.set_frame_pos(box_frm, Vec3::new(99.0, 88.0, 77.0));
        world.update_frame(box_frm);

        // Restore puts it back and consumes the saved temp info.
        assert!(world.box_placement_restore_info(box_frm));
        assert_eq!(world.frames[&box_frm].parent, Some(parent));
        assert!(approx_vec3(
            world.frames[&box_frm].local_pos,
            Vec3::new(1.0, 3.0, 4.0)
        ));
        assert!(world.box_placement_get_start_point(box_frm).is_none());
        assert!(!world.box_placement_restore_info(box_frm));
    }

    #[test]
    fn box_placement_get_next_dest_on_world_car_and_other_actor() {
        let mut world = GameMissionWorld::new();

        // Case 1: plain world destination (no actor ancestor) -> placed with BOXID_NONE.
        let b1 = world.create_frame(FrameType::Visual);
        let d1 = world.create_frame(FrameType::Dummy);
        world.set_frame_pos(d1, Vec3::new(5.0, 1.0, 2.0));
        world.update_frame(d1);
        world.box_placement_dest_add(d1, 7);
        assert_eq!(world.box_placement_get_box_dest(7), 1);

        world.box_placement_get_next_dest(Some(b1), Some(d1));
        assert_eq!(world.box_placement_get_box_dest(7), 0);
        assert_eq!(world.box_placement_get_box(BOXID_NONE), 1);
        assert!(approx_vec3(
            world.frames[&b1].local_pos,
            Vec3::new(5.0, 1.0, 2.0)
        ));

        // Case 2: destination on a car with special_dynamic_colls = false -> on = false, not in dyn coll.
        let car_frm = world.create_frame(FrameType::Model);
        let car_id = world.register_car(CarState {
            actor_id: 500,
            frame: car_frm,
            special_dynamic_colls: false,
            ..CarState::default()
        });
        let d2 = world.create_frame(FrameType::Dummy);
        world.link_frame(d2, Some(car_frm), 0);
        world.box_placement_dest_add(d2, 8);
        let b2 = world.create_frame(FrameType::Visual);

        world.box_placement_get_next_dest(Some(b2), Some(d2));
        let b2_entry = world.boxes.iter().find(|b| b.frame == b2).unwrap();
        assert_eq!(b2_entry.id, BOXID_NONE);
        assert!(!b2_entry.on);
        assert!(!b2_entry.coll.inserted);
        assert_eq!(world.box_placement_count_on_car(car_id, BOXID_NONE), 1);

        // Case 3: car with special_dynamic_colls = true -> on = true and inserted.
        world.cars.get_mut(&car_id).unwrap().special_dynamic_colls = true;
        let d3 = world.create_frame(FrameType::Dummy);
        world.link_frame(d3, Some(car_frm), 0);
        world.box_placement_dest_add(d3, 8);
        let b3 = world.create_frame(FrameType::Visual);
        world.box_placement_get_next_dest(Some(b3), Some(d3));
        let b3_entry = world.boxes.iter().find(|b| b.frame == b3).unwrap();
        assert!(b3_entry.on);
        assert!(b3_entry.coll.inserted);

        // Case 4: non-car actor ancestor -> box is NOT placed in `boxes`.
        let other_frm = world.create_frame(FrameType::Model);
        world.frames.get_mut(&other_frm).unwrap().actor = Some(777);
        world.frames.get_mut(&other_frm).unwrap().actor_type = Some(ActorType::Human);
        let d4 = world.create_frame(FrameType::Dummy);
        world.link_frame(d4, Some(other_frm), 0);
        let b4 = world.create_frame(FrameType::Visual);
        world.box_placement_get_next_dest(Some(b4), Some(d4));
        assert!(!world.boxes.iter().any(|b| b.frame == b4));
    }

    #[test]
    fn box_placement_enemy_dest_move_and_car_recompile() {
        let mut world = GameMissionWorld::new();

        let b_low = world.create_frame(FrameType::Visual);
        world.set_frame_pos(b_low, Vec3::new(1.0, 0.0, 0.0));
        world.update_frame(b_low);
        world.box_placement_add(b_low, 42);

        let b_high = world.create_frame(FrameType::Visual);
        world.set_frame_pos(b_high, Vec3::new(1.0, 4.0, 0.0));
        world.update_frame(b_high);
        world.box_placement_add(b_high, 42);

        // Higher box has lower (10 - y)^2 at same horizontal distance -> preferred.
        let picked = world.box_placement_get_enemy_dest(false, Vec3::ZERO, 42);
        assert_eq!(picked, Some(b_high));

        // Add two destinations of id 42; carrying a box returns the LAST destination.
        let d_first = world.create_frame(FrameType::Dummy);
        let d_last = world.create_frame(FrameType::Dummy);
        world.set_frame_pos(d_last, Vec3::new(20.0, 0.0, 0.0));
        world.update_frame(d_last);
        world.box_placement_dest_add(d_first, 42);
        world.box_placement_dest_add(d_last, 42);
        assert_eq!(
            world.box_placement_get_enemy_dest(true, Vec3::ZERO, 42),
            Some(d_last)
        );
        assert_eq!(world.box_placement_get_box(42), 2);
        assert_eq!(world.box_placement_get_box_dest(42), 2);

        // MoveBoxToDest moves FIRST box (b_low) to LAST dest (d_last).
        assert!(world.box_placement_move_box_to_dest(42));
        assert_eq!(world.box_placement_get_box(42), 1);
        assert_eq!(world.box_placement_get_box_dest(42), 1);
        assert!(approx_vec3(
            world.frames[&b_low].local_pos,
            Vec3::new(20.0, 0.0, 0.0)
        ));

        // Attach remaining box to a car and test BoxRecompileBoxForCar + count_on_car.
        let car_frm = world.create_frame(FrameType::Model);
        let car_id = world.register_car(CarState {
            actor_id: 101,
            frame: car_frm,
            ..CarState::default()
        });
        world.link_frame(b_high, Some(car_frm), 0);
        assert_eq!(world.box_placement_count_on_car(car_id, 42), 1);

        world.box_recompile_box_for_car(Some(car_id), false);
        let bh = world.boxes.iter().find(|b| b.frame == b_high).unwrap();
        assert!(!bh.on);
        assert!(!bh.coll.inserted);

        world.box_recompile_box_for_car(Some(car_id), true);
        let bh = world.boxes.iter().find(|b| b.frame == b_high).unwrap();
        assert!(bh.on);
        assert!(bh.coll.inserted);
    }

    #[test]
    fn save_game_roundtrip_full_and_partial_and_atomic_errors() {
        let mut world = GameMissionWorld::new();
        world.game_time = 123456;
        world.game_frames = 4321;
        world.mission_number = 16;
        world.hud.show_flags = INDF_TIMER;
        world.hud.timer_interval = 1000;
        world.hud.timer_hour = 1;
        world.hud.timer_minute = 23;
        world.hud.timer_second = 45;
        world.score_on = true;
        world.score = 9900;
        world.music_volume = 0.5;
        world.city_music = 3;
        world.city_music_old = 2;
        world.next_i_show_id = 10;
        world.character_stack = vec![100.0, 75.5];
        world.float_stack = vec![1.25, -3.5, 42.0];
        let inv = InventorySaveRecord {
            right_hand: GameItem {
                id: 10,
                clip_out: 0,
                ammo_loaded: 50,
                ammo_spare: 150,
                using_object_tag: 0,
            },
            ..InventorySaveRecord::default()
        };
        world.inventory_stack.push(inv.clone());
        world.sledovacka.payload = vec![0xDE, 0xAD, 0xBE, 0xEF];
        world.i_shows.push(IShowEntry {
            id: 1,
            flags: ISHOWF_LOOP,
            name: Some("music/theme.ogg".to_string()),
            volume: 0.8,
            has_show: true,
            event: 0,
            playing: true,
            paused: false,
            current_pos: 7777,
            applied_volume: 0.4,
        });
        // City music show must be skipped in SaveGameSave!
        world.i_shows.push(IShowEntry {
            id: 2,
            flags: ISHOWF_CITY_MUSIC,
            name: Some("music/city.ogg".to_string()),
            volume: 1.0,
            has_show: true,
            event: 0,
            playing: true,
            paused: false,
            current_pos: 1111,
            applied_volume: 0.5,
        });
        world.i_show_fades.push(IShowFade {
            id: 1,
            from: 0.0,
            to: 1.0,
            time: 200,
            length: 1000,
        });
        world
            .using_object
            .saved_weapons
            .push(UsingObjectSaveRecord {
                item: GameItem {
                    id: 9,
                    clip_out: 0,
                    ammo_loaded: 7,
                    ammo_spare: 21,
                    using_object_tag: 0,
                },
                pos: Vec3::new(1.0, 2.0, 3.0),
                rot: Quat::IDENTITY,
                radius_sq: 0.5,
            });

        let size_budget = world.save_game_get_size(true);
        let mut bytes = Vec::new();
        assert!(world.save_game_save(&mut bytes, true));
        assert!(bytes.len() <= size_budget as usize);

        // SaveGameLoadBefore reads mission_number without advancing.
        let mut target = GameMissionWorld::new();
        target.music_volume = 0.5;
        assert!(target.save_game_load_before(&bytes));
        assert_eq!(target.mission_number, 16);
        assert!(target.keep_mission_number);

        // SaveGameLoad restores all fields accurately.
        let mut cursor = 0usize;
        assert!(target.save_game_load(&bytes, &mut cursor));
        assert_eq!(cursor, bytes.len());
        assert_eq!(target.game_time, 123456);
        assert_eq!(target.game_frames, 4321);
        assert_eq!(target.hud.show_flags & INDF_TIMER, INDF_TIMER);
        assert_eq!(target.hud.timer_hour, 1);
        assert_eq!(target.hud.timer_minute, 23);
        assert_eq!(target.hud.timer_second, 45);
        assert_eq!(target.score, 9900);
        assert_eq!(target.hud.bonus_count, 9900);
        assert_eq!(target.i_shows.len(), 1);
        assert_eq!(target.i_shows[0].id, 1);
        assert_eq!(target.i_shows[0].current_pos, 7777);
        assert!(approx(target.i_shows[0].volume, 0.8));
        assert!(approx(target.i_shows[0].applied_volume, 0.4));
        assert_eq!(target.i_show_fades.len(), 1);
        assert_eq!(target.character_stack, vec![100.0, 75.5]);
        assert_eq!(target.float_stack, vec![1.25, -3.5, 42.0]);
        assert_eq!(target.inventory_stack, vec![inv]);
        assert_eq!(target.using_object.saved_weapons.len(), 1);

        // Non-full save zeroes fade/show counts and sets city_music to -1.
        let mut partial = Vec::new();
        assert!(world.save_game_save(&mut partial, false));
        let mut target2 = GameMissionWorld::new();
        let mut c2 = 0usize;
        assert!(target2.save_game_load(&partial, &mut c2));
        assert_eq!(target2.city_music, -1);
        assert_eq!(target2.city_music_old, -1);
        assert!(target2.i_shows.is_empty());
        assert!(target2.i_show_fades.is_empty());

        // Atomic failure on wrong version or truncated data: target2 stays intact.
        let mut bad = bytes.clone();
        bad[0] = 99;
        let mut bad_cursor = 0usize;
        assert!(!target2.save_game_load(&bad, &mut bad_cursor));
        assert!(!target2.save_game_load_before(&bad));
        assert_eq!(bad_cursor, 0);
        assert_eq!(target2.game_time, 123456);

        let truncated = &bytes[..bytes.len() - 5];
        assert!(!target2.save_game_load(truncated, &mut bad_cursor));
        assert_eq!(bad_cursor, 0);
        assert_eq!(target2.game_time, 123456);
    }

    #[test]
    fn cb_lightness_filters_visual_types_and_walks_subtree() {
        let mut world = GameMissionWorld::new();
        let root = world.create_frame(FrameType::Visual);
        world.frames.get_mut(&root).unwrap().visual_type = Some(VisualType::Object);

        let child_morph = world.create_frame(FrameType::Visual);
        world.frames.get_mut(&child_morph).unwrap().visual_type = Some(VisualType::SingleMorph);
        world.link_frame(child_morph, Some(root), 0);

        let child_lensf = world.create_frame(FrameType::Visual);
        world.frames.get_mut(&child_lensf).unwrap().visual_type = Some(VisualType::LensFlare);
        world.link_frame(child_lensf, Some(root), 0);

        let child_dummy = world.create_frame(FrameType::Dummy);
        world.link_frame(child_dummy, Some(root), 0);

        let grand_singlemesh = world.create_frame(FrameType::Visual);
        world.frames.get_mut(&grand_singlemesh).unwrap().visual_type = Some(VisualType::SingleMesh);
        world.link_frame(grand_singlemesh, Some(child_dummy), 0);

        world.cb_lightness(root, 0.35);

        assert!(approx(world.frames[&root].lightness, 0.35));
        assert!(approx(world.frames[&child_morph].lightness, 0.35));
        assert!(approx(world.frames[&grand_singlemesh].lightness, 0.35));
        // LensFlare and Dummy are NOT modified by cbLightness!
        assert!(approx(world.frames[&child_lensf].lightness, 1.0));
        assert!(approx(world.frames[&child_dummy].lightness, 1.0));
    }

    #[test]
    fn add_shoot_light_allocates_from_back_and_exhausts_pool() {
        let mut world = GameMissionWorld::new();
        for expected in (0..NUM_SHOOT_LIGHTS).rev() {
            let slot = world
                .add_shoot_light(Vec3::new(1.0, 2.0, 3.0), 7.0, 50, 1)
                .unwrap();
            assert_eq!(slot, expected);
            let light_frm = world.shoot_lights[slot].light;
            let f = &world.frames[&light_frm];
            assert!(f.on);
            assert_eq!(f.parent, Some(world.primary_sector));
            let l = f.light.as_ref().unwrap();
            assert!(approx(l.near_range, 3.5));
            assert!(approx(l.far_range, 7.0));
            assert!((0.8..=1.201).contains(&l.diffuse_power));
        }
        // Pool full -> returns None.
        assert!(world.add_shoot_light(Vec3::ZERO, 5.0, 50, 0).is_none());
        assert_eq!(
            world.frames[&world.primary_sector].sector_lights.len(),
            NUM_SHOOT_LIGHTS
        );
    }

    #[test]
    fn pause_and_play_all_sounds_roundtrip() {
        let mut world = GameMissionWorld::new();
        let s1 = world.create_frame(FrameType::Sound);
        {
            let f = world.frames.get_mut(&s1).unwrap();
            let snd = f.sound.as_mut().unwrap();
            snd.is_playing = true;
            snd.curr_time = 4500;
            snd.volume = 0.7;
            snd.volume_out = 0.25;
            snd.loop_flag = true;
        }
        world.link_frame(s1, Some(world.primary_sector), 0);

        let s2 = world.create_frame(FrameType::Sound);
        {
            let f = world.frames.get_mut(&s2).unwrap();
            let snd = f.sound.as_mut().unwrap();
            snd.is_playing = false;
        }
        world.link_frame(s2, Some(world.backdrop_sector), 0);

        world.i_shows.push(IShowEntry {
            id: 5,
            has_show: true,
            event: 0,
            playing: true,
            ..IShowEntry::default()
        });

        world.pause_all_sounds();
        assert!(world.dabing_paused);
        assert_eq!(world.stop_sounds.len(), 1);
        assert_eq!(world.stop_sounds[0].sound, s1);
        assert!(!world.frames[&s1].on);
        assert!(!world.frames[&s1].sound.as_ref().unwrap().is_playing);
        assert_eq!(world.paused_i_shows, vec![5]);
        assert!(world.i_shows[0].paused);

        world.play_all_sounds(true);
        assert!(!world.dabing_paused);
        assert!(world.stop_sounds.is_empty());
        assert!(world.paused_i_shows.is_empty());
        assert!(world.frames[&s1].on);
        let snd1 = world.frames[&s1].sound.as_ref().unwrap();
        assert!(snd1.is_playing);
        assert_eq!(snd1.curr_time, 4500);
        assert!(approx(snd1.volume, 0.7));
        assert!(approx(snd1.volume_out, 0.25));
        assert!(snd1.loop_flag);
        assert!(snd1.force_update_count >= 1);
        assert!(world.i_shows[0].playing);
        assert!(!world.i_shows[0].paused);
    }

    #[test]
    fn scratch_add_recompile_cluster_reuse_eviction_and_delete() {
        let mut world = GameMissionWorld::new();
        let car_frm = world.create_frame(FrameType::Model);
        let body_frm = world.create_frame(FrameType::Visual);
        world.frames.get_mut(&body_frm).unwrap().projector_mode = ShadowMode::Mode2;
        world.link_frame(body_frm, Some(car_frm), 0);

        let car_id = world.register_car(CarState {
            actor_id: 10,
            frame: car_frm,
            vehicle_pos: Vec3::new(0.0, 1.0, 0.0),
            velocity: Vec3::new(0.0, 0.0, 10.0),
            mass: 1000.0,
            special_dynamic_colls: false,
        });

        // Excluded deform zones are rejected.
        assert!(world
            .scratch_add(
                Some(car_id),
                Some(body_frm),
                DEFZONE_GLASS,
                Vec3::new(1.0, 1.0, 0.0),
                Vec3::new(0.0, 0.0, 20000.0),
            )
            .is_none());

        // Add 3 nearby scratches at the same spot -> uses slots 99, 98, 97.
        let hit_pos = Vec3::new(1.0, 1.0, 0.0);
        let i1 = world
            .scratch_add(
                Some(car_id),
                Some(body_frm),
                DEFZONE_BODY,
                hit_pos,
                Vec3::new(27500.0, 0.0, 0.0),
            )
            .unwrap();
        assert_eq!(i1, 99);
        // Projector mode restored to Mode2.
        assert_eq!(world.frames[&body_frm].projector_mode, ShadowMode::Mode2);
        // Force 27500 / mass 1000 / 55 = 0.5.
        let proj_frm = world.scratches[i1].frame.unwrap();
        assert!(approx(world.frames[&proj_frm].local_scale.x, 0.5));
        assert!(approx(
            world.frames[&proj_frm].projector.as_ref().unwrap().alpha,
            0.3
        ));

        let i2 = world
            .scratch_add(
                Some(car_id),
                Some(body_frm),
                DEFZONE_BODY,
                hit_pos,
                Vec3::new(1000.0, 0.0, 0.0),
            )
            .unwrap();
        let i3 = world
            .scratch_add(
                Some(car_id),
                Some(body_frm),
                DEFZONE_BODY,
                hit_pos,
                Vec3::new(1000.0, 0.0, 0.0),
            )
            .unwrap();
        assert_eq!(i2, 98);
        assert_eq!(i3, 97);

        // 4th hit within 0.4 m reuses slot 99 (lowest hits, first found) and increments hits -> alpha 0.4!
        let i4 = world
            .scratch_add(
                Some(car_id),
                Some(body_frm),
                DEFZONE_BODY,
                hit_pos,
                Vec3::new(1000.0, 0.0, 0.0),
            )
            .unwrap();
        assert_eq!(i4, 99);
        assert_eq!(world.scratches[99].hits, 1);
        assert!(approx(
            world.frames[&proj_frm].projector.as_ref().unwrap().alpha,
            0.4
        ));

        // Zero-face target releases slot back.
        let empty_frm = world.create_frame(FrameType::Visual);
        world.frames.get_mut(&empty_frm).unwrap().receiver_faces = 0;
        world.frames.get_mut(&empty_frm).unwrap().receiver_faces_t = 0;
        assert!(world
            .scratch_add(
                Some(car_id),
                Some(empty_frm),
                DEFZONE_DOOR,
                Vec3::new(5.0, 0.0, 0.0),
                Vec3::new(5000.0, 0.0, 0.0),
            )
            .is_none());

        // ScratchDeleteFromCar unlinks & turns off but preserves `.car`.
        world.scratch_delete_from_car(car_id);
        assert!(!world.frames[&proj_frm].on);
        assert_eq!(world.frames[&proj_frm].parent, None);
        assert_eq!(world.scratches[99].car, Some(car_id));
    }

    #[test]
    fn scratch_get_free_idx_returns_neg_one_when_all_owned_by_same_car() {
        let mut world = GameMissionWorld::new();
        let frm = world.create_frame(FrameType::Visual);
        let len = world.scratches.len();
        for idx in 0..len {
            world.scratches[idx].car = Some(77);
            world.scratches[idx].car_frame = Some(frm);
            if let Some(pf) = world.scratches[idx].frame {
                world.set_frame_pos(pf, Vec3::new((idx as f32) * 10.0, 0.0, 0.0));
                world.update_frame(pf);
            }
        }
        // No free slot, all belong to car 77 -> safely returns -1 without out-of-bounds write.
        assert_eq!(
            world.scratch_get_free_idx(77, frm, Vec3::new(-50.0, 0.0, 0.0)),
            -1
        );

        // If slot 12 belongs to another car at 10 m and slot 45 belongs to another car at 30 m,
        // eviction picks slot 45 (farthest beyond 5 m) and resets its hits.
        world.scratches[12].car = Some(88);
        world.scratches[12].hits = 4;
        if let Some(pf) = world.scratches[12].frame {
            world.set_frame_pos(pf, Vec3::new(10.0, 0.0, 0.0));
            world.update_frame(pf);
        }
        world.scratches[45].car = Some(99);
        world.scratches[45].hits = 3;
        if let Some(pf) = world.scratches[45].frame {
            world.set_frame_pos(pf, Vec3::new(30.0, 0.0, 0.0));
            world.update_frame(pf);
        }
        assert_eq!(
            world.scratch_get_free_idx(77, frm, Vec3::new(-50.0, 0.0, 0.0)),
            45
        );
        assert_eq!(world.scratches[45].hits, 0);
    }

    #[test]
    fn scratch_recompile_and_save_error_caps() {
        let mut world = GameMissionWorld::new();
        let car_frm = world.create_frame(FrameType::Model);
        let door_frm = world.create_frame(FrameType::Visual);
        world.frames.get_mut(&door_frm).unwrap().projector_mode = ShadowMode::Mode0;
        world.link_frame(door_frm, Some(car_frm), 0);
        let car_id = world.register_car(CarState {
            actor_id: 22,
            frame: car_frm,
            ..CarState::default()
        });
        let idx = world
            .scratch_add(
                Some(car_id),
                Some(door_frm),
                DEFZONE_DOOR,
                Vec3::new(0.5, 0.5, 0.0),
                Vec3::new(f32::NAN, 0.0, 0.0),
            )
            .unwrap();
        let proj_frm = world.scratches[idx].frame.unwrap();
        let before = world.frames[&proj_frm]
            .projector
            .as_ref()
            .unwrap()
            .projection_count;
        world.scratch_recompile(car_id, door_frm);
        let after = world.frames[&proj_frm]
            .projector
            .as_ref()
            .unwrap()
            .projection_count;
        assert_eq!(after, before + 1);
        assert_eq!(world.frames[&door_frm].projector_mode, ShadowMode::Mode0);

        // Sledovacka save failure leaves output untouched.
        world.sledovacka.force_save_fail = true;
        let mut out = vec![0xAA, 0xBB];
        assert!(!world.save_game_save(&mut out, true));
        assert_eq!(out, vec![0xAA, 0xBB]);

        // Deserialization rejects huge counts cleanly without allocating.
        world.sledovacka.force_save_fail = false;
        let mut crafted = Vec::new();
        assert!(world.save_game_save(&mut crafted, true));
        // Overwrite num_floats (offset 0x26) with an excessive count.
        crafted[0x26..0x2a].copy_from_slice(&(1_000_000i32).to_le_bytes());
        let mut cursor = 0usize;
        assert!(!world.save_game_load(&crafted, &mut cursor));
        assert_eq!(cursor, 0);
    }

    #[test]
    fn dead_human_and_hydrant_and_inter_city_and_road_block() {
        let mut world = GameMissionWorld::new();

        // DelDeadHumanForTick
        world.dead_humans = vec![10, 20, 30];
        assert!(world.del_dead_human_for_tick(20));
        assert_eq!(world.dead_humans, vec![10, 30]);
        assert!(!world.del_dead_human_for_tick(999));

        // AddHydrant: rejected on low particles or > 150 m away.
        let hyd = world.create_frame(FrameType::Dummy);
        world.set_frame_pos(hyd, Vec3::new(10.0, 0.0, 0.0));
        world.update_frame(hyd);
        world.particles_option = OPTION_MEDIUM;
        assert!(!world.add_hydrant(hyd));
        world.particles_option = OPTION_HIGH;
        assert!(world.add_hydrant(hyd));
        assert_eq!(world.hydrants.len(), 1);
        assert_eq!(world.spawned_particles.len(), 1);
        assert_eq!(world.spawned_particles[0].kind, PARTICLE_HYDRANT);
        let snd_frm = world.hydrants[0].frame.unwrap();
        assert_eq!(
            world.frames[&snd_frm]
                .sound
                .as_ref()
                .unwrap()
                .sound_table_id,
            Some(SOUND_HYDRANT)
        );
        assert!(world.frames[&snd_frm].sound.as_ref().unwrap().loop_flag);

        let far_hyd = world.create_frame(FrameType::Dummy);
        world.set_frame_pos(far_hyd, Vec3::new(200.0, 0.0, 0.0));
        world.update_frame(far_hyd);
        assert!(!world.add_hydrant(far_hyd));

        // InterCity_GameInit: 0 when closed, 9 normally, 13 in mise16-mesto.
        world.inter_city_game_init(false, "mise16-mesto");
        assert_eq!(world.num_inter_city, 0);

        world.inter_city_game_init(true, "mise01-mesto");
        assert_eq!(world.num_inter_city, 9);
        assert_eq!(world.inter_city_boxes.len(), 9);
        assert_eq!(world.inter_city_boxes[0].coll.coll_type, DYNCOLL_OBB);
        assert_eq!(world.inter_city_boxes[0].coll.flags, DYNCOLLF_TRIGGER);
        assert!(world.inter_city_boxes[0].coll.inserted);

        world.inter_city_game_init(true, "MISE16-MESTO");
        assert_eq!(world.num_inter_city, 13);
        assert_eq!(world.inter_city_boxes.len(), 13);
        // Verify matrix * inv_matrix == identity for first and last barriers.
        for idx in [0, 12] {
            let prod = world.inter_city_boxes[idx]
                .matrix
                .mul_affine(&world.inter_city_boxes[idx].inv_matrix);
            assert!(approx(prod.m[0][0], 1.0));
            assert!(approx(prod.m[1][1], 1.0));
            assert!(approx(prod.m[2][2], 1.0));
            assert!(approx_vec3(prod.translation(), Vec3::ZERO));
        }

        // RoadBlock::assign_from & RoadBlock::destroy
        let src = RoadBlock::new(42, true, vec![100, 200, 300]);
        let mut dst = RoadBlock::new(1, false, vec![9]);
        dst.assign_from(&src);
        assert_eq!(dst, src);
        dst.destroy();
        assert_eq!(dst.node, 0);
        assert!(!dst.active);
        assert!(dst.actors.is_empty());
    }
}
