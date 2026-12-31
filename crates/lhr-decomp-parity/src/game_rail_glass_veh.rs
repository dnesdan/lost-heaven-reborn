#![forbid(unsafe_code)]
//! Remaining Game.exe Railway, Turnout, Wagon, Breakable Glass, Debris,
//! Racing Segment, Console, Enabled Cars, Carcyclopedia, and Component Factory
//! helpers - ported from `mafia-re`.
//!
//! All 43 functions in Wave 13 slice 94 (`Game.exe`) are implemented as a
//! self-contained, safe Rust module derived from `mafia-re`:
//! - `game/vehicles/C_railway.cpp` (16 functions)
//! - `game/vehicles/C_turnout.cpp` (4 functions)
//! - `game/vehicles/C_wagon.cpp` (1 function)
//! - `game/vehicles/VE_BreakageGlass.cpp` & `.h` (7 functions)
//! - `game/vehicles/VE_Debris.cpp` (3 functions)
//! - `game/ui/C_racing_optimal_path.cpp` (1 function)
//! - `game/ui/console.cpp` (5 functions)
//! - `game/ui/g_loadsave.cpp` (1 function)
//! - `game/ui/g_m_carc.cpp` (5 functions)
//! - `game/ui/g_m_comps.h` (1 function)

use std::collections::BTreeMap;
use std::f32::consts::{FRAC_PI_2, PI};
use std::ops::{Add, Sub};

// ---------------------------------------------------------------------------
// Engine Constants & Limits
// ---------------------------------------------------------------------------

/// Marginal zero threshold matching `ls3df/ls3df.h`.
pub const MRG_ZERO: f32 = 1e-8;
/// Collision mask for glass shard raycasts (`VE_BreakageGlass.cpp`).
pub const SHARD_COLL_FLAGS: u32 = 0xffff;
/// Mesh level flag cleared on generated glass shard meshes (`I3d_common.h`).
pub const MESHF_ENVMAP: u32 = 0x1;
/// Actor type constant for `C_turnout` (`actors/C_actor.h`).
pub const ACTOR_TURNOUT: u32 = 0x18;
/// Animation tick end flag (`S_rail_human::SetAnim`).
pub const ANIMTICK_END: u32 = 0x1;
/// Point 3D sound type (`I3DSOUND_POINT`).
pub const I3DSOUND_POINT: u32 = 1;
/// Frame type constants (`I3d_common.h`).
pub const FRAME_NULL: u32 = 0;
pub const FRAME_VISUAL: u32 = 1;
pub const FRAME_MODEL: u32 = 6;
/// Visual subtype constant (`I3D_VISUAL_OBJECT`).
pub const I3D_VISUAL_OBJECT: u32 = 0;

/// Rail passenger state constants (`RH_*`, `C_railway.h`).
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

/// Rail passenger animation indices (`RANIM_*`, `C_railway.h`).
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

/// Rail door state constants (`RDOORS_*`, `C_railway.h`).
pub const RDOORS_CLOSED: i32 = 0;
pub const RDOORS_OPEN: i32 = 1;
pub const RDOORS_CLOSING: i32 = 2;
pub const RDOORS_OPENING: i32 = 3;

/// Rail window state constants (`RWINDOW_*`, `C_railway.h`).
pub const RWINDOW_BROKEN: i32 = 0;
pub const RWINDOW_WHOLE: i32 = 1;
pub const RWINDOW_CRACKED: i32 = 2;

/// Turnout state constants (`TURNOUT_*`, `C_turnout.h`).
pub const TURNOUT_RAIL1: i32 = 0;
pub const TURNOUT_RAIL2: i32 = 1;
pub const TURNOUT_TO_RAIL1: i32 = 2;
pub const TURNOUT_TO_RAIL2: i32 = 3;

/// Console vertex buffer capacity (`CONSOLE_MAX_VERTS`, `console.cpp`).
pub const CONSOLE_MAX_VERTS: usize = 1000;

/// Enabled cars descriptor masks (`g_loadsave.h`).
pub const CAR_INDEX_MASK: u32 = 0xffff;
pub const CAR_LEVEL_SHIFT: u32 = 16;

/// Carcyclopedia UI item IDs (`g_m_carc.h`).
pub const CARC_WINDOW_LIST: u32 = 1;
pub const CARC_WINDOW_SHOW: u32 = 2;
pub const CARC_VIEW: u32 = 3;
pub const CARC_LIST: u32 = 20;
pub const CARC_NAME: u32 = 50;
pub const CARC_SECOND_NAME: u32 = 51;
pub const CARC_DESCRIPTION: u32 = 52;
pub const CARC_COLORS: u32 = 102;

/// Default Carcyclopedia turntable speed in degrees/sec (`g_m_carc.cpp`).
pub const CARC_SPEED: f32 = 1000.0 / 60.0;

/// Menu mouse button flag (`MENUMOUSE_LEFT`, `g_menu.h`).
pub const MENUMOUSE_LEFT: u32 = 0x1;

/// DirectInput scancodes used by `GM_Carcyclopedia::OnKey`.
pub const DIK_ESCAPE: u8 = 0x01;
pub const DIK_RETURN: u8 = 0x1c;
pub const DIK_H: u8 = 0x23;
pub const DIK_C: u8 = 0x2e;
pub const DIK_SPACE: u8 = 0x39;
pub const DIK_NUMPAD7: u8 = 0x47;
pub const DIK_NUMPAD8: u8 = 0x48;
pub const DIK_NUMPAD9: u8 = 0x49;
pub const DIK_NUMPAD4: u8 = 0x4b;
pub const DIK_NUMPAD6: u8 = 0x4d;
pub const DIK_NUMPAD1: u8 = 0x4f;
pub const DIK_NUMPAD2: u8 = 0x50;
pub const DIK_NUMPAD3: u8 = 0x51;
pub const DIK_NUMPADENTER: u8 = 0x9c;
pub const DIK_HOME: u8 = 0xc7;
pub const DIK_UP: u8 = 0xc8;
pub const DIK_PRIOR: u8 = 0xc9;
pub const DIK_LEFT: u8 = 0xcb;
pub const DIK_RIGHT: u8 = 0xcd;
pub const DIK_END: u8 = 0xcf;
pub const DIK_DOWN: u8 = 0xd0;
pub const DIK_NEXT: u8 = 0xd1;

/// Defensive bounds to prevent unbounded loops or allocations.
pub const MAX_HIERARCHY_DEPTH: usize = 512;
pub const MAX_RAIL_ENTRIES: usize = 4096;
pub const MAX_DOOR_LEAVES: usize = 1024;
pub const MAX_RAIL_WINDOWS: usize = 1024;
pub const MAX_GLASS_POOL: usize = 2048;
pub const MAX_GLASS_FACES: usize = 200;
pub const MAX_CUT_ITERATIONS: usize = 512;
pub const MAX_DEBRIS_BATCH: usize = 4096;
pub const MAX_DEBRIS: usize = 16384;
pub const MAX_FLASH_BATCH: usize = 4096;
pub const MAX_FLASHES: usize = 16384;
pub const MAX_CONSOLE_TICK_STEPS: usize = 4096;
pub const MAX_MENU_CHILDREN: usize = 4096;

/// `C_turnout::LoadData` binary chunk size (1+1+4*6+32+32 = 90 bytes).
pub const TURNOUT_CHUNK_SIZE: usize = 90;

/// Type aliases avoiding raw `[T; N]` return types in function signatures.
pub type FontCharTable = [FontChar; 256];
pub type FixedName32 = [u8; 32];
pub type OSegmentPosArray = [Vec3; 10];
pub type OSegmentWidthArray = [f32; 10];
pub type EnabledCarBits = [u32; 4];

// ---------------------------------------------------------------------------
// Core Math, RNG, Timer & Engine Support Types
// ---------------------------------------------------------------------------

/// 3D vector matching `S_vector` (`ls3df/I3D/I3d_math.h`).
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

    pub fn is_finite(self) -> bool {
        self.x.is_finite() && self.y.is_finite() && self.z.is_finite()
    }

    pub fn scale(self, s: f32) -> Self {
        Self::new(self.x * s, self.y * s, self.z * s)
    }

    pub fn dot(self, rhs: Self) -> f32 {
        self.x * rhs.x + self.y * rhs.y + self.z * rhs.z
    }

    pub fn cross(self, rhs: Self) -> Self {
        Self::new(
            self.y * rhs.z - self.z * rhs.y,
            self.z * rhs.x - self.x * rhs.z,
            self.x * rhs.y - self.y * rhs.x,
        )
    }

    pub fn magnitude(self) -> f32 {
        self.dot(self).sqrt()
    }

    /// Exact `S_vector::Normalize` from `I3d_math.h` with non-finite guard.
    pub fn normalize(&mut self) {
        let sq = self.dot(*self);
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

    pub fn normalized(mut self) -> Self {
        self.normalize();
        self
    }

    /// Distance from plane through `p` with normal `n` (`S_vector::DistanceToPlane`).
    pub fn distance_to_plane(self, p: Self, n: Self) -> f32 {
        self.dot(n) - p.dot(n)
    }

    /// Row-vector transform by 4x4 affine matrix (`v * m`).
    pub fn mul_matrix(self, m: &Mat4) -> Self {
        Self::new(
            self.x * m.m[0][0] + self.y * m.m[1][0] + self.z * m.m[2][0] + m.m[3][0],
            self.x * m.m[0][1] + self.y * m.m[1][1] + self.z * m.m[2][1] + m.m[3][1],
            self.x * m.m[0][2] + self.y * m.m[1][2] + self.z * m.m[2][2] + m.m[3][2],
        )
    }

    /// Rotation-only transform by upper-left 3x3 (`S_vector::RotateByMatrix`).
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

impl Sub for Vec3 {
    type Output = Self;

    fn sub(self, rhs: Self) -> Self {
        Self::new(self.x - rhs.x, self.y - rhs.y, self.z - rhs.z)
    }
}

/// 2D texture coordinate matching `S_vector2`.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Vec2 {
    pub u: f32,
    pub v: f32,
}

impl Vec2 {
    pub const fn new(u: f32, v: f32) -> Self {
        Self { u, v }
    }
}

/// Quaternion matching `S_quat` (`s = cos(a/2)`, `v = axis * sin(a/2)`).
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

    /// Constructs a rotation quaternion about `axis` by `angle` radians (`S_quat::Make`).
    pub fn make(axis: Vec3, angle: f32) -> Self {
        if !axis.is_finite() || !angle.is_finite() {
            return Self::IDENTITY;
        }
        let norm = axis.normalized();
        let half = angle * 0.5;
        let (sin_h, cos_h) = half.sin_cos();
        Self {
            s: cos_h,
            v: norm.scale(sin_h),
        }
    }
}

/// 4x4 row-major matrix matching `S_matrix` (`D3DMATRIX`).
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

    pub fn row_vec3(&self, row: usize) -> Vec3 {
        if row >= 4 {
            return Vec3::ZERO;
        }
        Vec3::new(self.m[row][0], self.m[row][1], self.m[row][2])
    }

    pub fn from_pos_dir(pos: Vec3, dir: Vec3, roll: f32) -> Self {
        let fwd = if dir.magnitude() > MRG_ZERO {
            dir.normalized()
        } else {
            Vec3::new(0.0, 0.0, 1.0)
        };
        let up_ref = if fwd.y.abs() > 0.999 {
            Vec3::new(0.0, 0.0, 1.0)
        } else {
            Vec3::new(0.0, 1.0, 0.0)
        };
        let mut right = up_ref.cross(fwd).normalized();
        let mut up = fwd.cross(right).normalized();
        if roll.is_finite() && roll.abs() > MRG_ZERO {
            let (sr, cr) = roll.sin_cos();
            let r_new = right.scale(cr).add(up.scale(sr));
            let u_new = up.scale(cr).sub(right.scale(sr));
            right = r_new;
            up = u_new;
        }
        Self {
            m: [
                [right.x, right.y, right.z, 0.0],
                [up.x, up.y, up.z, 0.0],
                [fwd.x, fwd.y, fwd.z, 0.0],
                [pos.x, pos.y, pos.z, 1.0],
            ],
        }
    }

    /// Inverts an affine 4x4 matrix in place (`S_matrix::Invert`).
    pub fn invert(&mut self) -> bool {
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
        if !det.is_finite() || det.abs() < MRG_ZERO {
            return false;
        }
        let inv_det = 1.0 / det;

        let r00 = c00 * inv_det;
        let r01 = (a02 * a21 - a01 * a22) * inv_det;
        let r02 = (a01 * a12 - a02 * a11) * inv_det;
        let r10 = c01 * inv_det;
        let r11 = (a00 * a22 - a02 * a20) * inv_det;
        let r12 = (a02 * a10 - a00 * a12) * inv_det;
        let r20 = c02 * inv_det;
        let r21 = (a01 * a20 - a00 * a21) * inv_det;
        let r22 = (a00 * a11 - a01 * a10) * inv_det;

        let tx = self.m[3][0];
        let ty = self.m[3][1];
        let tz = self.m[3][2];

        self.m = [
            [r00, r01, r02, 0.0],
            [r10, r11, r12, 0.0],
            [r20, r21, r22, 0.0],
            [
                -(tx * r00 + ty * r10 + tz * r20),
                -(tx * r01 + ty * r11 + tz * r21),
                -(tx * r02 + ty * r12 + tz * r22),
                1.0,
            ],
        ];
        true
    }
}

/// Plane equation `normal . x + d = 0` (`S_plane`, `VE_BreakageGlass.cpp`).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Plane {
    pub normal: Vec3,
    pub d: f32,
}

impl Plane {
    pub fn intersection(&self, pos: Vec3, dir: Vec3) -> Option<Vec3> {
        let denom = self.normal.dot(dir);
        if !denom.is_finite() || denom.abs() < MRG_ZERO {
            return None;
        }
        let f = -(self.normal.dot(pos) + self.d) / denom;
        if !f.is_finite() {
            return None;
        }
        Some(pos.add(dir.scale(f)))
    }
}

/// MSVC-compatible LCG matching `rand()` / `rnd(n)` in `Game.exe`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MsvcRng {
    state: u32,
}

impl Default for MsvcRng {
    fn default() -> Self {
        Self::new(1)
    }
}

impl MsvcRng {
    pub const fn new(seed: u32) -> Self {
        Self { state: seed }
    }

    pub fn next_rand(&mut self) -> i32 {
        self.state = self.state.wrapping_mul(214_013).wrapping_add(2_531_011);
        ((self.state >> 16) & 0x7fff) as i32
    }

    pub fn rnd(&mut self, max: i32) -> i32 {
        if max <= 0 {
            return 0;
        }
        self.next_rand() % max
    }
}

/// Period timer matching `S_timer` (`game/tools.h`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PeriodTimer {
    pub time: u32,
    pub period: u32,
}

impl Default for PeriodTimer {
    fn default() -> Self {
        Self {
            time: 0,
            period: 200,
        }
    }
}

impl PeriodTimer {
    pub fn reset(&mut self, period: u32) {
        self.time = 0;
        self.period = period;
    }

    pub fn tick(&mut self, dt: u32) -> bool {
        self.time = self.time.saturating_add(dt);
        if self.time <= self.period {
            return false;
        }
        self.time = self.time.saturating_sub(self.period);
        true
    }
}

// ---------------------------------------------------------------------------
// Scene, Frame, Mesh, Material, Texture & Collision Abstractions
// ---------------------------------------------------------------------------

pub type FrameId = usize;
pub type MeshId = usize;
pub type MaterialId = usize;
pub type TextureId = usize;

/// Mesh triangle indices matching `I3D_triface`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct TriFace {
    pub vi: [u16; 3],
}

impl TriFace {
    pub const fn new(a: u16, b: u16, c: u16) -> Self {
        Self { vi: [a, b, c] }
    }
}

/// Mesh vertex matching `I3D_vertex`.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Vertex {
    pub pos: Vec3,
    pub normal: Vec3,
    pub tex: Vec2,
}

/// Bounding box computed on mesh levels.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct BBox {
    pub min: Vec3,
    pub max: Vec3,
}

/// Texture record in the scene store.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextureAsset {
    pub name: String,
    pub alpha_name: String,
    pub flags: u32,
    pub ref_count: u32,
}

/// Material record matching `I3D_material`.
#[derive(Debug, Clone, PartialEq)]
pub struct MaterialAsset {
    pub ambient: Vec3,
    pub diffuse: Vec3,
    pub texture: Option<TextureId>,
    pub ref_count: u32,
}

impl Default for MaterialAsset {
    fn default() -> Self {
        Self {
            ambient: Vec3::ZERO,
            diffuse: Vec3::ZERO,
            texture: None,
            ref_count: 1,
        }
    }
}

/// Face group matching `I3D_face_group`.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct FaceGroup {
    pub material: Option<MaterialId>,
    pub faces: Vec<TriFace>,
}

/// Mesh LOD level matching `I3D_mesh_level`.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct MeshLevel {
    pub vertices: Vec<Vertex>,
    pub fgroups: Vec<FaceGroup>,
    pub mesh_flags: u32,
    pub bbox: BBox,
    pub ref_count: u32,
}

impl MeshLevel {
    pub fn update_bbox(&mut self) {
        if self.vertices.is_empty() {
            self.bbox = BBox::default();
            return;
        }
        let mut min = self.vertices[0].pos;
        let mut max = self.vertices[0].pos;
        for v in &self.vertices[1..] {
            min.x = min.x.min(v.pos.x);
            min.y = min.y.min(v.pos.y);
            min.z = min.z.min(v.pos.z);
            max.x = max.x.max(v.pos.x);
            max.y = max.y.max(v.pos.y);
            max.z = max.z.max(v.pos.z);
        }
        self.bbox = BBox { min, max };
    }
}

/// Mesh object matching `I3D_mesh_object`.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct MeshAsset {
    pub lods: Vec<MeshLevel>,
    pub bound_updated: bool,
    pub ref_count: u32,
}

/// Scene frame matching `I3D_frame` / `I3D_visual` / `I3D_object` / `I3D_model`.
#[derive(Debug, Clone, PartialEq)]
pub struct SceneFrame {
    pub name: String,
    pub property: String,
    pub frame_type: u32,
    pub visual_type: u32,
    pub on: bool,
    pub pos: Vec3,
    pub dir: Vec3,
    pub roll: f32,
    pub rot: Quat,
    pub matrix: Mat4,
    pub parent: Option<FrameId>,
    pub children: Vec<FrameId>,
    pub mesh: Option<MeshId>,
    pub sector_assigned: bool,
    pub sector_pos: Option<Vec3>,
    pub debustized: bool,
    pub vertices_updated: bool,
    pub update_count: u32,
    pub tick_total: u32,
    pub ref_count: u32,
}

impl Default for SceneFrame {
    fn default() -> Self {
        Self {
            name: String::new(),
            property: String::new(),
            frame_type: FRAME_NULL,
            visual_type: 0,
            on: true,
            pos: Vec3::ZERO,
            dir: Vec3::new(0.0, 0.0, 1.0),
            roll: 0.0,
            rot: Quat::IDENTITY,
            matrix: Mat4::IDENTITY,
            parent: None,
            children: Vec::new(),
            mesh: None,
            sector_assigned: false,
            sector_pos: None,
            debustized: false,
            vertices_updated: false,
            update_count: 0,
            tick_total: 0,
            ref_count: 1,
        }
    }
}

/// 3D sound playback event captured by `SceneStore`.
#[derive(Debug, Clone, PartialEq)]
pub struct SoundEvent {
    pub file: String,
    pub sound_type: u32,
    pub pos: Vec3,
    pub range_near: f32,
    pub range_far: f32,
    pub volume: f32,
    pub looped: bool,
    pub fade: f32,
}

/// Collision line test result (`gifCollision.TestLineV`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GroundHit {
    pub point: Vec3,
    pub normal: Vec3,
}

/// Deterministic scene, resource, and collision context backing frame/mesh/glass operations.
#[derive(Debug, Clone)]
pub struct SceneStore {
    pub primary_sector: Option<FrameId>,
    pub frames: Vec<SceneFrame>,
    pub meshes: Vec<MeshAsset>,
    pub materials: Vec<MaterialAsset>,
    pub textures: Vec<TextureAsset>,
    pub played_sounds: Vec<SoundEvent>,
    pub ground_plane_y: Option<f32>,
    pub ground_plane_normal: Vec3,
    pub active_camera_dir: Vec3,
    pub fail_texture_load: bool,
    pub fail_visual_create: bool,
    pub fail_debris_prepare: bool,
}

impl Default for SceneStore {
    fn default() -> Self {
        Self::new()
    }
}

impl SceneStore {
    pub fn new() -> Self {
        let mut store = Self {
            primary_sector: None,
            frames: Vec::new(),
            meshes: Vec::new(),
            materials: Vec::new(),
            textures: Vec::new(),
            played_sounds: Vec::new(),
            ground_plane_y: None,
            ground_plane_normal: Vec3::new(0.0, 1.0, 0.0),
            active_camera_dir: Vec3::new(0.0, 0.0, 1.0),
            fail_texture_load: false,
            fail_visual_create: false,
            fail_debris_prepare: false,
        };
        let root = store.create_frame("PrimarySector", FRAME_NULL, 0);
        store.primary_sector = Some(root);
        store
    }

    pub fn create_frame(&mut self, name: &str, frame_type: u32, visual_type: u32) -> FrameId {
        let id = self.frames.len();
        self.frames.push(SceneFrame {
            name: name.to_string(),
            frame_type,
            visual_type,
            ..SceneFrame::default()
        });
        id
    }

    pub fn create_visual_object(&mut self, name: &str) -> FrameId {
        self.create_frame(name, FRAME_VISUAL, I3D_VISUAL_OBJECT)
    }

    pub fn try_create_visual_object(&mut self, name: &str) -> Option<FrameId> {
        if self.fail_visual_create {
            return None;
        }
        Some(self.create_visual_object(name))
    }

    pub fn create_material(&mut self) -> MaterialId {
        let id = self.materials.len();
        self.materials.push(MaterialAsset::default());
        id
    }

    pub fn duplicate_material(&mut self, dst: MaterialId, src: MaterialId) -> bool {
        let Some(src_mat) = self.materials.get(src).cloned() else {
            return false;
        };
        let Some(dst_mat) = self.materials.get_mut(dst) else {
            return false;
        };
        let old_tex = dst_mat.texture;
        dst_mat.ambient = src_mat.ambient;
        dst_mat.diffuse = src_mat.diffuse;
        dst_mat.texture = src_mat.texture;
        if let Some(tex) = src_mat.texture {
            if let Some(t) = self.textures.get_mut(tex) {
                t.ref_count = t.ref_count.saturating_add(1);
            }
        }
        if let Some(prev) = old_tex {
            if let Some(t) = self.textures.get_mut(prev) {
                t.ref_count = t.ref_count.saturating_sub(1);
            }
        }
        true
    }

    pub fn add_ref_material(&mut self, mat: MaterialId) {
        if let Some(m) = self.materials.get_mut(mat) {
            m.ref_count = m.ref_count.saturating_add(1);
        }
    }

    pub fn release_material(&mut self, mat: MaterialId) {
        if let Some(m) = self.materials.get_mut(mat) {
            m.ref_count = m.ref_count.saturating_sub(1);
        }
    }

    pub fn create_texture(
        &mut self,
        name: &str,
        alpha_name: &str,
        flags: u32,
    ) -> Option<TextureId> {
        if self.fail_texture_load {
            return None;
        }
        let id = self.textures.len();
        self.textures.push(TextureAsset {
            name: name.to_string(),
            alpha_name: alpha_name.to_string(),
            flags,
            ref_count: 1,
        });
        Some(id)
    }

    pub fn set_material_texture(&mut self, mat: MaterialId, tex: TextureId) {
        if mat >= self.materials.len() || tex >= self.textures.len() {
            return;
        }
        if let Some(t) = self.textures.get_mut(tex) {
            t.ref_count = t.ref_count.saturating_add(1);
        }
        let old_tex = self.materials[mat].texture.replace(tex);
        if let Some(prev) = old_tex {
            if let Some(t) = self.textures.get_mut(prev) {
                t.ref_count = t.ref_count.saturating_sub(1);
            }
        }
    }

    pub fn release_texture(&mut self, tex: TextureId) {
        if let Some(t) = self.textures.get_mut(tex) {
            t.ref_count = t.ref_count.saturating_sub(1);
        }
    }

    pub fn create_mesh(&mut self) -> MeshId {
        let id = self.meshes.len();
        self.meshes.push(MeshAsset {
            lods: Vec::new(),
            bound_updated: false,
            ref_count: 1,
        });
        id
    }

    pub fn duplicate_mesh(&mut self, dst: MeshId, src: MeshId) -> bool {
        let Some(src_mesh) = self.meshes.get(src).cloned() else {
            return false;
        };
        if let Some(dst_mesh) = self.meshes.get_mut(dst) {
            dst_mesh.lods = src_mesh.lods;
            dst_mesh.bound_updated = src_mesh.bound_updated;
            return true;
        }
        false
    }

    pub fn release_mesh(&mut self, mesh: MeshId) {
        if let Some(m) = self.meshes.get_mut(mesh) {
            m.ref_count = m.ref_count.saturating_sub(1);
        }
    }

    pub fn add_ref_frame(&mut self, frame: FrameId) {
        if let Some(f) = self.frames.get_mut(frame) {
            f.ref_count = f.ref_count.saturating_add(1);
        }
    }

    pub fn release_frame(&mut self, frame: FrameId) {
        if let Some(f) = self.frames.get_mut(frame) {
            f.ref_count = f.ref_count.saturating_sub(1);
        }
    }

    pub fn link_frame(&mut self, child: FrameId, new_parent: Option<FrameId>) {
        if child >= self.frames.len() {
            return;
        }
        if let Some(old_parent) = self.frames[child].parent {
            if let Some(pf) = self.frames.get_mut(old_parent) {
                pf.children.retain(|&c| c != child);
            }
        }
        self.frames[child].parent = new_parent;
        if let Some(np) = new_parent {
            if np != child {
                if let Some(pf) = self.frames.get_mut(np) {
                    if !pf.children.contains(&child) {
                        pf.children.push(child);
                    }
                }
            }
        }
    }

    pub fn set_frame_pos(&mut self, frame: FrameId, pos: Vec3) {
        if let Some(f) = self.frames.get_mut(frame) {
            if pos.is_finite() {
                f.pos = pos;
                f.matrix = Mat4::from_pos_dir(f.pos, f.dir, f.roll);
            }
        }
    }

    pub fn set_frame_dir(&mut self, frame: FrameId, dir: Vec3, roll: f32) {
        if let Some(f) = self.frames.get_mut(frame) {
            if dir.is_finite() && roll.is_finite() {
                f.dir = dir;
                f.roll = roll;
                f.matrix = Mat4::from_pos_dir(f.pos, f.dir, f.roll);
            }
        }
    }

    pub fn set_frame_dir1(&mut self, frame: FrameId, dir: Vec3, _up: Vec3) {
        self.set_frame_dir(frame, dir, 0.0);
    }

    pub fn set_frame_rot(&mut self, frame: FrameId, rot: Quat) {
        if let Some(f) = self.frames.get_mut(frame) {
            f.rot = rot;
        }
    }

    pub fn set_frame_on(&mut self, frame: FrameId, on: bool) {
        if let Some(f) = self.frames.get_mut(frame) {
            f.on = on;
        }
    }

    pub fn set_frame_sector(&mut self, frame: FrameId) {
        if let Some(f) = self.frames.get_mut(frame) {
            f.sector_assigned = true;
        }
    }

    /// `I3D_scene::SetFrameSectorPos` — assigns a frame's sector from an explicit world position.
    pub fn set_frame_sector_pos(&mut self, frame: FrameId, pos: Vec3) {
        if let Some(f) = self.frames.get_mut(frame) {
            f.sector_assigned = true;
            if pos.is_finite() {
                f.sector_pos = Some(pos);
            }
        }
    }

    pub fn update_frame(&mut self, frame: FrameId) {
        if let Some(f) = self.frames.get_mut(frame) {
            f.matrix = Mat4::from_pos_dir(f.pos, f.dir, f.roll);
            f.update_count = f.update_count.saturating_add(1);
        }
    }

    pub fn find_child_frame(&self, root: FrameId, target: &str) -> Option<FrameId> {
        let mut stack = vec![(root, 0usize)];
        while let Some((id, depth)) = stack.pop() {
            if depth > MAX_HIERARCHY_DEPTH {
                continue;
            }
            let Some(frame) = self.frames.get(id) else {
                continue;
            };
            if id != root && frame.name.eq_ignore_ascii_case(target) {
                return Some(id);
            }
            for &child in frame.children.iter().rev() {
                stack.push((child, depth.saturating_add(1)));
            }
        }
        None
    }

    pub fn test_line_v(
        &self,
        origin: Vec3,
        delta: Vec3,
        out_point: &mut Vec3,
        out_normal: &mut Vec3,
        _flags: u32,
        _extra: u32,
    ) -> bool {
        let Some(plane_y) = self.ground_plane_y else {
            return false;
        };
        if !origin.is_finite() || !delta.is_finite() || !plane_y.is_finite() {
            return false;
        }
        let end_y = origin.y + delta.y;
        if (origin.y >= plane_y && end_y <= plane_y) || (origin.y <= plane_y && end_y >= plane_y) {
            if delta.y.abs() < MRG_ZERO {
                return false;
            }
            let t = (plane_y - origin.y) / delta.y;
            if (0.0..=1.0).contains(&t) {
                *out_point = origin.add(delta.scale(t));
                *out_normal = if self.ground_plane_normal.magnitude() > MRG_ZERO {
                    self.ground_plane_normal.normalized()
                } else {
                    Vec3::new(0.0, 1.0, 0.0)
                };
                return true;
            }
        }
        false
    }
}

// ===========================================================================
// GROUP 1: Railway Helpers (game/vehicles/C_railway.cpp - 16 functions)
// ===========================================================================

/// Passenger animation table entry (`S_rail_anim`, `C_railway.h`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RailAnimDesc {
    pub index: i32,
    pub file: &'static str,
    pub use_track: bool,
    pub once: bool,
}

/// Complete passenger animation table (`ranims[27]`, `C_railway.cpp`).
pub const RAIL_ANIMS: [RailAnimDesc; 27] = [
    RailAnimDesc {
        index: 0,
        file: "breath1.i3d",
        use_track: false,
        once: false,
    },
    RailAnimDesc {
        index: 1,
        file: "walk1.i3d",
        use_track: false,
        once: false,
    },
    RailAnimDesc {
        index: 2,
        file: "salina nastup.i3d",
        use_track: true,
        once: false,
    },
    RailAnimDesc {
        index: 3,
        file: "salina vystup.i3d",
        use_track: true,
        once: false,
    },
    RailAnimDesc {
        index: 4,
        file: "x sed1.I3D",
        use_track: false,
        once: false,
    },
    RailAnimDesc {
        index: 5,
        file: "right1.i3d",
        use_track: false,
        once: false,
    },
    RailAnimDesc {
        index: 6,
        file: "left1.i3d",
        use_track: false,
        once: false,
    },
    RailAnimDesc {
        index: 7,
        file: "smrt stoj zada A.I3D",
        use_track: false,
        once: true,
    },
    RailAnimDesc {
        index: 8,
        file: "smrt stoj zada B.I3D",
        use_track: false,
        once: true,
    },
    RailAnimDesc {
        index: 9,
        file: "smrt stoj zada C.I3D",
        use_track: false,
        once: true,
    },
    RailAnimDesc {
        index: 10,
        file: "smrt stoj zada D.I3D",
        use_track: false,
        once: true,
    },
    RailAnimDesc {
        index: 11,
        file: "smrt stoj zada E.I3D",
        use_track: false,
        once: true,
    },
    RailAnimDesc {
        index: 12,
        file: "x smrt zidle01.I3D",
        use_track: false,
        once: true,
    },
    RailAnimDesc {
        index: 13,
        file: "x smrt zidle02.I3D",
        use_track: false,
        once: true,
    },
    RailAnimDesc {
        index: 14,
        file: "salindriver.I3D",
        use_track: false,
        once: false,
    },
    RailAnimDesc {
        index: 15,
        file: "x sed panika01.I3D",
        use_track: false,
        once: false,
    },
    RailAnimDesc {
        index: 16,
        file: "x sed panika02.I3D",
        use_track: false,
        once: false,
    },
    RailAnimDesc {
        index: 17,
        file: "panika stoj stativ01a.I3D",
        use_track: false,
        once: true,
    },
    RailAnimDesc {
        index: 18,
        file: "panika stoj stativ01b.I3D",
        use_track: false,
        once: true,
    },
    RailAnimDesc {
        index: 19,
        file: "panika stoj stativ01c.I3D",
        use_track: false,
        once: true,
    },
    RailAnimDesc {
        index: 20,
        file: "panika stoj stativ02a.I3D",
        use_track: false,
        once: true,
    },
    RailAnimDesc {
        index: 21,
        file: "panika stoj stativ02b.I3D",
        use_track: false,
        once: true,
    },
    RailAnimDesc {
        index: 22,
        file: "panika stoj stativ02c.I3D",
        use_track: false,
        once: true,
    },
    RailAnimDesc {
        index: 23,
        file: "StrojTramSmrt.I3D",
        use_track: false,
        once: true,
    },
    RailAnimDesc {
        index: 24,
        file: "StrojTramSmrt02.I3D",
        use_track: false,
        once: true,
    },
    RailAnimDesc {
        index: 25,
        file: "ZenSalsez02.I3D",
        use_track: false,
        once: true,
    },
    RailAnimDesc {
        index: 26,
        file: "ZenSalsez01.I3D",
        use_track: false,
        once: true,
    },
];

/// Lightweight animation machine state for `S_rail_human::SetAnim`.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct RailAnimMachine {
    pub active: bool,
    pub current_file: String,
    pub once: bool,
    pub use_track: bool,
    pub end_on_tick: bool,
    pub ticked_ms: u32,
}

impl RailAnimMachine {
    pub fn set_anim(&mut self, desc: RailAnimDesc) {
        self.current_file = desc.file.to_string();
        self.once = desc.once;
        self.use_track = desc.use_track;
        self.active = true;
    }

    pub fn tick(&mut self, time: u32) -> u32 {
        self.ticked_ms = self.ticked_ms.saturating_add(time);
        if self.end_on_tick {
            ANIMTICK_END
        } else {
            0
        }
    }
}

/// Rail vehicle passenger (`S_rail_human`, `C_railway.h`).
#[derive(Debug, Clone, PartialEq)]
pub struct RailHuman {
    pub state: i32,
    pub frame_model: Option<FrameId>,
    pub anim_container: Option<RailAnimMachine>,
    pub should_keep_sitting: i32,
    pub animation_number: i32,
    pub new_animation_number: i32,
    pub wagon_index: u32,
    pub seat_index: i32,
    pub anim_running: bool,
    pub target_position: Vec3,
    pub look_target: Vec3,
    pub fear: PeriodTimer,
    pub old_state: i32,
    pub old_animation_number: i32,
    pub inverse_global_matrix: Mat4,
    pub flags: i32,
}

impl Default for RailHuman {
    fn default() -> Self {
        Self {
            state: RH_CHOOSE_ENTRY,
            frame_model: None,
            anim_container: None,
            should_keep_sitting: 0,
            animation_number: -1,
            new_animation_number: RANIM_BREATH,
            wagon_index: 0,
            seat_index: -1,
            anim_running: false,
            target_position: Vec3::ZERO,
            look_target: Vec3::ZERO,
            fear: PeriodTimer::default(),
            old_state: RH_CHOOSE_ENTRY,
            old_animation_number: -1,
            inverse_global_matrix: Mat4::IDENTITY,
            flags: 0,
        }
    }
}

impl RailHuman {
    /// Helper matching `S_rail_human::SetAnim(uint time)`.
    pub fn set_anim(&mut self, time: u32, scene: &mut SceneStore) {
        if self.new_animation_number != self.animation_number {
            if let Some(anim) = self.anim_container.as_mut() {
                if let Some(desc) = RAIL_ANIMS.get(self.new_animation_number as usize) {
                    anim.set_anim(*desc);
                }
            }
        }
        if let Some(anim) = self.anim_container.as_mut() {
            if anim.active && (anim.tick(time) & ANIMTICK_END) != 0 {
                self.anim_running = false;
            }
        }
        if let Some(model_id) = self.frame_model {
            if let Some(frame) = scene.frames.get_mut(model_id) {
                frame.tick_total = frame.tick_total.saturating_add(time);
            }
            scene.update_frame(model_id);
        }
        self.animation_number = self.new_animation_number;
    }

    /// `S_rail_human::DoPanic` (`Game.exe` RVA `0x84550`, `C_railway.cpp:583`).
    ///
    /// A sitting passenger enters `RH_SCARED_SITTING`; a standing/moving
    /// passenger saves its state & animation and enters `RH_PANIC` for `time` ms.
    pub fn do_panic(&mut self, time: u32, rng: &mut MsvcRng, scene: &mut SceneStore) {
        match self.state {
            RH_FIND_SEAT | RH_TO_SEAT | RH_SIT_DOWN | RH_STAND_UP | RH_TO_EXIT
            | RH_TURN_TO_EXIT | RH_ALIGHT_ANIM | RH_WALK_OUT | RH_UNLINK => {
                self.old_state = self.state;
                self.state = RH_PANIC;
                self.new_animation_number = rng.rnd(6) + RANIM_PANIKA_STOJ;
                self.old_animation_number = self.animation_number;
                self.fear.reset(time);
                self.set_anim(1, scene);
            }
            RH_SITTING => {
                self.state = RH_SCARED_SITTING;
                self.new_animation_number = rng.rnd(2) + RANIM_SED_PANIKA;
                self.fear.reset(time);
                self.set_anim(1, scene);
            }
            _ => {}
        }
    }

    /// `S_rail_human::IsWoman` (`Game.exe` RVA `0x862b0`, `C_railway.cpp:929`).
    ///
    /// Inspects the `"back1"` child frame's property string; if longer than 3
    /// bytes and starting with `'B'`/`'b'`, returns `true`.
    pub fn is_woman(&self, scene: &SceneStore) -> bool {
        let Some(model_id) = self.frame_model else {
            return false;
        };
        let Some(back_id) = scene.find_child_frame(model_id, "back1") else {
            return false;
        };
        let Some(back) = scene.frames.get(back_id) else {
            return false;
        };
        let bytes = back.property.as_bytes();
        // Original copies into char prop[64] and checks strlen(prop) > 3.
        let capped_len = bytes.len().min(63);
        if capped_len > 3 {
            let upper = bytes[0].to_ascii_uppercase();
            if upper == b'B' {
                return true;
            }
        }
        false
    }
}

/// Entry pair of a rail vehicle (`rail_entry`, `C_railway.h`).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct RailEntry {
    pub inner_pos: Vec3,
    pub outer_pos: Vec3,
}

/// Dynamic entry list of a rail vehicle (`rail_entries`, `C_railway.h`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct RailEntries {
    pub entries: Vec<RailEntry>,
}

impl RailEntries {
    /// `rail_entries::AddEntry` (`Game.exe` RVA `0x94cd0`, `C_railway.cpp:3920`).
    pub fn add_entry(&mut self, entry: &RailEntry) -> bool {
        if !entry.inner_pos.is_finite() || !entry.outer_pos.is_finite() {
            return false;
        }
        if self.entries.len() >= MAX_RAIL_ENTRIES {
            return false;
        }
        self.entries.push(*entry);
        true
    }

    /// `rail_entries::Destroy` (`Game.exe` RVA `0x94d40`, `C_railway.cpp:3935`).
    pub fn destroy(&mut self) {
        self.entries.clear();
    }

    pub fn num_entries(&self) -> usize {
        self.entries.len()
    }
}

/// Sliding/swinging doors of a rail vehicle (`rail_doors`, `C_railway.h`).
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
            axis: Vec3::new(0.0, 1.0, 0.0),
            rot_right: Quat::IDENTITY,
            rot_left: Quat::IDENTITY,
            angle: 0.0,
            speed: 1.0,
            max_angle: FRAC_PI_2,
        }
    }
}

impl RailDoors {
    /// `rail_doors::Open` (`Game.exe` RVA `0x96800`, `C_railway.cpp:4318`).
    pub fn open(&mut self) {
        if self.state != RDOORS_OPEN {
            self.state = RDOORS_OPENING;
        }
    }

    /// `rail_doors::Close` (`Game.exe` RVA `0x96810`, `C_railway.cpp:4326`).
    pub fn close(&mut self) {
        if self.state != RDOORS_CLOSED {
            self.state = RDOORS_CLOSING;
        }
    }

    /// `rail_doors::Place` (`Game.exe` RVA `0x96820`, `C_railway.cpp:4334`).
    pub fn place(&mut self, scene: &mut SceneStore) {
        self.rot_right = Quat::make(self.axis, -self.angle);
        self.rot_left = Quat::make(self.axis, self.angle);
        for &frm in &self.leaves_right {
            scene.set_frame_rot(frm, self.rot_right);
        }
        for &frm in &self.leaves_left {
            scene.set_frame_rot(frm, self.rot_left);
        }
    }

    /// `rail_doors::Tick` (`Game.exe` RVA `0x96900`, `C_railway.cpp:4347`).
    pub fn tick(&mut self, time: i32) {
        if !self.angle.is_finite() || !self.speed.is_finite() {
            return;
        }
        let dt = (time as f32) * 0.001;
        match self.state {
            RDOORS_OPENING => {
                self.angle += self.speed * dt;
                if self.angle >= FRAC_PI_2 {
                    self.angle = FRAC_PI_2;
                    self.state = RDOORS_OPEN;
                }
            }
            RDOORS_CLOSING => {
                self.angle -= self.speed * dt;
                if self.angle <= 0.0 {
                    self.angle = 0.0;
                    self.state = RDOORS_CLOSED;
                }
            }
            _ => {}
        }
    }

    /// `rail_doors::AddFrame` (`Game.exe` RVA `0x96970`, `C_railway.cpp:4372`).
    pub fn add_frame(&mut self, frm: FrameId, first: bool) -> bool {
        if first {
            if self.leaves_right.len() >= MAX_DOOR_LEAVES {
                return false;
            }
            self.leaves_right.push(frm);
        } else {
            if self.leaves_left.len() >= MAX_DOOR_LEAVES {
                return false;
            }
            self.leaves_left.push(frm);
        }
        true
    }

    /// `rail_doors::Init` (`Game.exe` RVA `0x96a40`, `C_railway.cpp:4400`).
    pub fn init(&mut self) {
        self.leaves_left.clear();
        self.leaves_right.clear();
        self.angle = 0.0;
        self.max_angle = FRAC_PI_2;
        self.speed = 1.0;
        self.axis = Vec3::new(0.0, 1.0, 0.0);
        self.rot_right = Quat::IDENTITY;
        self.rot_left = Quat::IDENTITY;
        self.state = RDOORS_CLOSED;
    }

    /// `rail_doors::Destroy` (`Game.exe` RVA `0x96a90`, `C_railway.cpp:4413`).
    pub fn destroy(&mut self) {
        self.leaves_right.clear();
        self.leaves_left.clear();
    }
}

/// Single window of a rail vehicle (`rail_window`, `C_railway.h`).
#[derive(Debug, Clone, PartialEq)]
pub struct RailWindow {
    pub state: i32,
    pub frame: Option<FrameId>,
    pub wagon_num: i32,
    pub cracked_mesh: Option<MeshId>,
    pub own_mesh: Option<MeshId>,
}

impl Default for RailWindow {
    fn default() -> Self {
        Self {
            state: RWINDOW_WHOLE,
            frame: None,
            wagon_num: -1,
            cracked_mesh: None,
            own_mesh: None,
        }
    }
}

impl RailWindow {
    /// `rail_window::Restore` (`Game.exe` RVA `0x96c40`, `C_railway.cpp:4474`).
    pub fn restore(&mut self, mat: Option<MaterialId>, scene: &mut SceneStore) {
        self.state = RWINDOW_WHOLE;
        if let Some(cracked) = self.cracked_mesh.take() {
            if let Some(frm) = self.frame {
                if let Some(f) = scene.frames.get_mut(frm) {
                    f.mesh = self.own_mesh;
                }
            }
            if let Some(mesh) = scene.meshes.get_mut(cracked) {
                if let Some(lod) = mesh.lods.get_mut(0) {
                    if let Some(fg) = lod.fgroups.get_mut(0) {
                        fg.material = mat;
                    }
                }
            }
            if let Some(m) = mat {
                scene.release_material(m);
            }
            scene.release_mesh(cracked);
            self.own_mesh = None;
        }
        if let Some(frm) = self.frame {
            scene.set_frame_on(frm, true);
        }
    }

    /// `rail_window::Hit` (`Game.exe` RVA `0x96cb0`, `C_railway.cpp:4492`).
    pub fn hit(
        &mut self,
        pos: Vec3,
        mat: Option<MaterialId>,
        glass: &mut BreakPlainGlass,
        scene: &mut SceneStore,
        rng: &mut MsvcRng,
    ) {
        let Some(frm) = self.frame else {
            return;
        };
        match self.state {
            RWINDOW_CRACKED => {
                glass.break_glass(frm, Some(pos), "lustr1.wav", true, scene, rng);
                self.state = RWINDOW_BROKEN;
                scene.set_frame_on(frm, false);
            }
            RWINDOW_WHOLE => {
                let own_mesh = scene.frames.get(frm).and_then(|f| f.mesh);
                self.own_mesh = own_mesh;
                if let Some(own) = own_mesh {
                    let cracked = scene.create_mesh();
                    if scene.duplicate_mesh(cracked, own) {
                        let old_mat = scene
                            .meshes
                            .get(cracked)
                            .and_then(|m| m.lods.first())
                            .and_then(|l| l.fgroups.first())
                            .and_then(|fg| fg.material);
                        if let Some(om) = old_mat {
                            scene.add_ref_material(om);
                        }
                        if let Some(new_mat) = mat {
                            if let Some(mesh) = scene.meshes.get_mut(cracked) {
                                if let Some(lod) = mesh.lods.get_mut(0) {
                                    if let Some(fg) = lod.fgroups.get_mut(0) {
                                        fg.material = Some(new_mat);
                                    }
                                }
                            }
                        }
                        self.cracked_mesh = Some(cracked);
                        self.state = RWINDOW_CRACKED;
                        if let Some(f) = scene.frames.get_mut(frm) {
                            f.mesh = Some(cracked);
                        }
                        scene.set_frame_on(frm, false);
                    }
                }
            }
            _ => {}
        }
    }
}

/// Window manager of a rail vehicle (`rail_glass`, `C_railway.h`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct RailGlass {
    pub unknown_0: i32,
    pub windows: Vec<RailWindow>,
    pub orig_material: Option<MaterialId>,
    pub glass_material: Option<MaterialId>,
}

impl RailGlass {
    /// `rail_glass::GameInit` (`Game.exe` RVA `0x96ac0`, `C_railway.cpp:4423`).
    pub fn game_init(&mut self, scene: &mut SceneStore) {
        if self.windows.is_empty() {
            return;
        }
        let first_mat = self.windows[0]
            .frame
            .and_then(|fid| scene.frames.get(fid))
            .and_then(|f| f.mesh)
            .and_then(|mid| scene.meshes.get(mid))
            .and_then(|m| m.lods.first())
            .and_then(|l| l.fgroups.first())
            .and_then(|fg| fg.material);
        self.orig_material = first_mat;
        let glass_mat = scene.create_material();
        if let Some(orig) = first_mat {
            scene.duplicate_material(glass_mat, orig);
        }
        if let Some(tex) = scene.create_texture("2ft19r.bmp", "2ft19r+.bmp", 4) {
            scene.set_material_texture(glass_mat, tex);
            scene.release_texture(tex);
        }
        self.glass_material = Some(glass_mat);
    }

    /// `rail_glass::GameDone` (`Game.exe` RVA `0x96b40`, `C_railway.cpp:4445`).
    pub fn game_done(&mut self, scene: &mut SceneStore) {
        let orig = self.orig_material;
        for window in &mut self.windows {
            window.restore(orig, scene);
        }
        self.windows.clear();
        if let Some(gm) = self.glass_material.take() {
            scene.release_material(gm);
        }
    }

    /// `rail_glass::AddWindow` (`Game.exe` RVA `0x96ba0`, `C_railway.cpp:4459`).
    pub fn add_window(&mut self, window: &RailWindow) -> bool {
        if self.windows.len() >= MAX_RAIL_WINDOWS {
            return false;
        }
        self.windows.push(window.clone());
        true
    }
}

// ===========================================================================
// GROUP 2: Turnout Helpers (game/vehicles/C_turnout.cpp - 4 functions)
// ===========================================================================

/// Dynamic bounding sphere collision record (`tDynamicCollObject` subset).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct TurnoutCollSphere {
    pub pos: Vec3,
    pub radius: f32,
}

/// Web path node table for `C_turnout::NodesOK`.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct WebPathTable {
    pub node_ids: Vec<u32>,
}

impl WebPathTable {
    /// Returns the index of `id` in `node_ids`, or `u32::MAX` (`-1`) if absent.
    pub fn find_node_id(&self, id: u32) -> u32 {
        for (idx, &nid) in self.node_ids.iter().enumerate() {
            if nid == id {
                return idx as u32;
            }
        }
        u32::MAX
    }
}

/// Rail switch/turnout actor (`C_turnout`, `C_turnout.h`).
#[derive(Debug, Clone, PartialEq)]
pub struct Turnout {
    pub actor_type: u32,
    pub pos: Vec3,
    pub dir: Vec3,
    pub max_angle: f32,
    pub turn_speed: f32,
    pub sound_id: i32,
    pub node_id: u32,
    pub rail1_node_id: u32,
    pub rail2_node_id: u32,
    pub rail1_name: FixedName32,
    pub rail2_name: FixedName32,
    pub switched: bool,
    pub rot_matrix: Mat4,
    pub angle: f32,
    pub coll: TurnoutCollSphere,
    pub state: i32,
}

impl Default for Turnout {
    fn default() -> Self {
        Self::new()
    }
}

fn write_fixed_cstr_32(src: &str) -> FixedName32 {
    let mut out = [0u8; 32];
    let bytes = src.as_bytes();
    let len = bytes.len().min(31);
    out[..len].copy_from_slice(&bytes[..len]);
    out
}

pub fn fixed_cstr_to_str(buf: &FixedName32) -> &str {
    let end = buf.iter().position(|&b| b == 0).unwrap_or(buf.len());
    std::str::from_utf8(&buf[..end]).unwrap_or("")
}

impl Turnout {
    /// `C_turnout::C_turnout` (`Game.exe` RVA `0xbc360`, `C_turnout.cpp:21`).
    pub fn new() -> Self {
        Self {
            actor_type: ACTOR_TURNOUT,
            pos: Vec3::ZERO,
            dir: Vec3::new(0.0, 0.0, 1.0),
            max_angle: 0.5,
            turn_speed: 0.004,
            sound_id: 0x85,
            node_id: 0x7b,
            rail1_node_id: 0x7c,
            rail2_node_id: 0x7d,
            rail1_name: write_fixed_cstr_32("rail1"),
            rail2_name: write_fixed_cstr_32("rail2"),
            switched: false,
            rot_matrix: Mat4::IDENTITY,
            angle: 0.0,
            coll: TurnoutCollSphere {
                pos: Vec3::ZERO,
                radius: 0.2,
            },
            state: TURNOUT_RAIL1,
        }
    }

    /// `C_turnout::LoadData` (`Game.exe` RVA `0xbc600`, `C_turnout.cpp:72`).
    ///
    /// Decodes the 90-byte mission chunk payload atomically with finite checks.
    pub fn load_data(&mut self, data: &[u8]) -> bool {
        if data.len() < TURNOUT_CHUNK_SIZE {
            return false;
        }
        let _version = data[0];
        let switched = data[1] != 0;
        let max_angle = f32::from_le_bytes([data[2], data[3], data[4], data[5]]);
        let turn_speed = f32::from_le_bytes([data[6], data[7], data[8], data[9]]);
        let sound_id = i32::from_le_bytes([data[10], data[11], data[12], data[13]]);
        let node_id = u32::from_le_bytes([data[14], data[15], data[16], data[17]]);
        let rail1_node_id = u32::from_le_bytes([data[18], data[19], data[20], data[21]]);
        let rail2_node_id = u32::from_le_bytes([data[22], data[23], data[24], data[25]]);

        if !max_angle.is_finite() || !turn_speed.is_finite() {
            return false;
        }

        let mut rail1_name = [0u8; 32];
        rail1_name.copy_from_slice(&data[26..58]);
        let mut rail2_name = [0u8; 32];
        rail2_name.copy_from_slice(&data[58..90]);

        self.switched = switched;
        self.max_angle = max_angle;
        self.turn_speed = turn_speed;
        self.sound_id = sound_id;
        self.node_id = node_id;
        self.rail1_node_id = rail1_node_id;
        self.rail2_node_id = rail2_node_id;
        self.rail1_name = rail1_name;
        self.rail2_name = rail2_name;
        true
    }

    /// `C_turnout::SetCollPos` (`Game.exe` RVA `0xbd270`, `C_turnout.cpp:306`).
    ///
    /// Places the collision sphere 0.8 m above `pos` along the rotated Y axis.
    pub fn set_coll_pos(&mut self) {
        let _x = Vec3::new(1.0, 0.0, 0.0).mul_matrix(&self.rot_matrix);
        let y = Vec3::new(0.0, 1.0, 0.0).mul_matrix(&self.rot_matrix);
        let _z = Vec3::new(0.0, 0.0, 1.0).mul_matrix(&self.rot_matrix);
        let next_pos = self.pos.add(y.scale(0.8));
        if next_pos.is_finite() {
            self.coll.pos = next_pos;
        }
    }

    /// `C_turnout::NodesOK` (`Game.exe` RVA `0xbd390`, `C_turnout.cpp:318`).
    ///
    /// Resolves the three path-web node indices and returns `true` iff all
    /// three exist and are pairwise distinct.
    pub fn nodes_ok(
        &self,
        web: &WebPathTable,
        node: &mut u32,
        rail1_node: &mut u32,
        rail2_node: &mut u32,
    ) -> bool {
        *node = web.find_node_id(self.node_id);
        *rail1_node = web.find_node_id(self.rail1_node_id);
        *rail2_node = web.find_node_id(self.rail2_node_id);
        let mut ok = true;
        if *node == u32::MAX || *rail1_node == u32::MAX || *rail2_node == u32::MAX {
            ok = false;
        }
        if *node == *rail1_node || *node == *rail2_node || *rail1_node == *rail2_node {
            ok = false;
        }
        ok
    }
}

// ===========================================================================
// GROUP 3: Wagon Frame Enumeration (game/vehicles/C_wagon.cpp - 1 function)
// ===========================================================================

/// `` `C_wagon::GameInit'::`26'::S_hlp::cbEnumFrame `` (`Game.exe` RVA `0xf5b30`,
/// `C_wagon.cpp:799`).
///
/// Recursively collects frames whose leaf name (after the last `'.'`) begins
/// with `"kolo"` (ASCII case-insensitive), visiting children in reverse order.
pub fn wagon_cb_enum_frame(scene: &SceneStore, root: FrameId, frames: &mut Vec<FrameId>) {
    fn walk(scene: &SceneStore, frm: FrameId, frames: &mut Vec<FrameId>, depth: usize) {
        if depth > MAX_HIERARCHY_DEPTH {
            return;
        }
        let Some(frame) = scene.frames.get(frm) else {
            return;
        };
        let mut name = frame.name.as_str();
        if let Some(dot_idx) = name.rfind('.') {
            name = &name[dot_idx + 1..];
        }
        let bytes = name.as_bytes();
        if bytes.len() >= 4 && bytes[..4].eq_ignore_ascii_case(b"kolo") {
            frames.push(frm);
        }
        for &child in frame.children.iter().rev() {
            walk(scene, child, frames, depth.saturating_add(1));
        }
    }
    walk(scene, root, frames, 0);
}

// ===========================================================================
// GROUP 4: Breakable Plain Glass (VE_BreakageGlass.cpp / .h - 7 functions)
// ===========================================================================

/// Single falling shard of a broken pane (`S_DICE_OBJ`, `VE_BreakageGlass.h`).
#[derive(Debug, Clone, PartialEq)]
pub struct GlassDiceObj {
    pub frame: Option<FrameId>,
    pub velocity: Vec3,
    pub roll: f32,
    pub roll_speed: f32,
    pub ground: Vec3,
    pub ground_normal: Vec3,
    pub active: bool,
    pub falling: bool,
    pub ground_tested: bool,
}

impl Default for GlassDiceObj {
    fn default() -> Self {
        Self {
            frame: None,
            velocity: Vec3::ZERO,
            roll: 0.0,
            roll_speed: 0.0,
            ground: Vec3::ZERO,
            ground_normal: Vec3::new(0.0, 1.0, 0.0),
            active: false,
            falling: false,
            ground_tested: false,
        }
    }
}

/// Collection of shards / merged objects for one broken glass pane (`S_DICE`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct GlassDice {
    pub frames: Vec<FrameId>,
    pub objs: Vec<GlassDiceObj>,
    pub num_objs: usize,
}

impl GlassDice {
    /// `S_DICE::operator=` (`Game.exe` RVA `0x162000`, `VE_BreakageGlass.h:80`).
    pub fn assign_from(&mut self, other: &Self) -> &mut Self {
        if std::ptr::eq(self, other) {
            return self;
        }
        self.frames = other.frames.clone();
        self.objs = other.objs.clone();
        self.num_objs = other.num_objs;
        self
    }

    fn release_contents(&mut self, scene: &mut SceneStore) {
        if !self.frames.is_empty() {
            for &frm in self.frames.iter().rev() {
                scene.link_frame(frm, None);
                scene.release_frame(frm);
            }
            self.frames.clear();
            self.objs.clear();
            self.num_objs = 0;
        } else if !self.objs.is_empty() {
            for obj in self.objs.iter_mut().rev() {
                if let Some(frm) = obj.frame.take() {
                    scene.release_frame(frm);
                }
            }
            self.objs.clear();
            self.num_objs = 0;
        }
    }
}

/// Merges settled shards of a broken pane into one visual object per parent
/// frame (`PrepareGlassSingleObject`, `VE_BreakageGlass.cpp:43`).
fn prepare_glass_single_object(dice: &mut GlassDice, scene: &mut SceneStore) -> bool {
    if dice.objs.is_empty() {
        return true;
    }
    let mut parents: Vec<Option<FrameId>> = Vec::new();
    for obj in dice.objs.iter().rev() {
        let parent = obj
            .frame
            .and_then(|fid| scene.frames.get(fid))
            .and_then(|f| f.parent);
        if !parents.contains(&parent) {
            parents.push(parent);
        }
    }
    let mat = dice.objs[0]
        .frame
        .and_then(|fid| scene.frames.get(fid))
        .and_then(|f| f.mesh)
        .and_then(|mid| scene.meshes.get(mid))
        .and_then(|m| m.lods.first())
        .and_then(|l| l.fgroups.first())
        .and_then(|fg| fg.material);

    for &parent in parents.iter().rev() {
        let mut center = Vec3::ZERO;
        let mut count = 0usize;
        for obj in dice.objs.iter().rev() {
            let Some(fid) = obj.frame else {
                continue;
            };
            let Some(f) = scene.frames.get(fid) else {
                continue;
            };
            if f.parent != parent {
                continue;
            }
            let src_verts = f
                .mesh
                .and_then(|mid| scene.meshes.get(mid))
                .and_then(|m| m.lods.first())
                .map(|l| l.vertices.as_slice())
                .unwrap_or(&[]);
            if src_verts.len() < 3 {
                continue;
            }
            center = center.add(f.pos);
            count = count.saturating_add(1);
        }
        if count == 0 {
            continue;
        }
        let merged_id = scene.create_visual_object("GlassMerged");
        scene.link_frame(merged_id, parent);
        center = center.scale(1.0 / count as f32);
        scene.set_frame_pos(merged_id, center);
        scene.set_frame_dir(merged_id, Vec3::new(0.0, 1.0, 0.0), 0.0);
        scene.update_frame(merged_id);
        scene.set_frame_sector(merged_id);

        let mut inv_obj = scene.frames[merged_id].matrix;
        let has_inv = inv_obj.invert();
        let cap_tris = count.min((u16::MAX as usize) / 3);
        let mut faces = Vec::with_capacity(cap_tris);
        let mut verts = Vec::with_capacity(cap_tris.saturating_mul(3));
        for obj in &dice.objs {
            if verts.len().saturating_add(3) > u16::MAX as usize {
                break;
            }
            let Some(fid) = obj.frame else {
                continue;
            };
            let Some(f) = scene.frames.get(fid) else {
                continue;
            };
            if f.parent != parent {
                continue;
            }
            let src_mat = f.matrix;
            let src_verts = f
                .mesh
                .and_then(|mid| scene.meshes.get(mid))
                .and_then(|m| m.lods.first())
                .map(|l| l.vertices.as_slice())
                .unwrap_or(&[]);
            if src_verts.len() < 3 {
                continue;
            }
            let Ok(base) = u16::try_from(verts.len()) else {
                break;
            };
            if base > u16::MAX - 2 {
                break;
            }
            for sv in &src_verts[..3] {
                let mut v = *sv;
                v.pos = v.pos.mul_matrix(&src_mat);
                v.normal = v.normal.rotate_by_matrix(&src_mat);
                if has_inv {
                    v.pos = v.pos.mul_matrix(&inv_obj);
                    v.normal = v.normal.rotate_by_matrix(&inv_obj);
                }
                verts.push(v);
            }
            faces.push(TriFace::new(base + 2, base + 1, base));
        }

        let mut level = MeshLevel {
            vertices: verts,
            fgroups: vec![FaceGroup {
                material: mat,
                faces,
            }],
            mesh_flags: 0,
            bbox: BBox::default(),
            ref_count: 1,
        };
        level.mesh_flags &= !MESHF_ENVMAP;
        level.update_bbox();

        let mesh_id = scene.create_mesh();
        scene.meshes[mesh_id].lods.push(level);
        scene.meshes[mesh_id].bound_updated = true;
        scene.frames[merged_id].mesh = Some(mesh_id);
        scene.frames[merged_id].vertices_updated = true;
        scene.update_frame(merged_id);
        dice.frames.push(merged_id);
    }

    for obj in &mut dice.objs {
        if let Some(fid) = obj.frame.take() {
            scene.link_frame(fid, None);
            scene.release_frame(fid);
        }
    }
    true
}

/// Plain breakable glass simulation system (`C_Break_plain_glass`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct BreakPlainGlass {
    pub frames: Vec<FrameId>,
    pub dices: Vec<GlassDice>,
    pub pool: Vec<GlassDice>,
    pub pool_last: usize,
    pub pool_size: usize,
    pub gravity: Vec3,
}

impl BreakPlainGlass {
    /// `C_Break_plain_glass::Init` (`Game.exe` RVA `0x160db0`, `VE_BreakageGlass.cpp:171`).
    pub fn init(&mut self, num: i32) -> bool {
        if num < 0 {
            return false;
        }
        let count = num as usize;
        if count > MAX_GLASS_POOL {
            return false;
        }
        let mut staged_pool = Vec::new();
        if staged_pool.try_reserve_exact(count).is_err() {
            return false;
        }
        staged_pool.resize_with(count, GlassDice::default);
        self.gravity = Vec3::new(0.0, -8.0, 0.0);
        self.pool_size = count;
        self.pool_last = count;
        self.pool = staged_pool;
        self.dices.clear();
        true
    }

    /// `C_Break_plain_glass::Done` (`Game.exe` RVA `0x160f40`, `VE_BreakageGlass.cpp:188`).
    pub fn done(&mut self, scene: &mut SceneStore) -> bool {
        for slot in self.pool.iter_mut().rev() {
            slot.release_contents(scene);
        }
        self.pool.clear();
        self.pool_size = 0;
        self.pool_last = 0;

        for dice in self.dices.iter_mut().rev() {
            dice.release_contents(scene);
        }
        self.dices.clear();

        for &frm in self.frames.iter().rev() {
            scene.set_frame_on(frm, true);
            scene.release_frame(frm);
        }
        self.frames.clear();
        true
    }

    /// `C_Break_plain_glass::~C_Break_plain_glass` (`Game.exe` RVA `0x1483d0`,
    /// `VE_BreakageGlass.h:95`).
    pub fn destroy(&mut self) {
        self.dices.clear();
        self.frames.clear();
        self.pool.clear();
        self.pool_size = 0;
        self.pool_last = 0;
    }

    /// `C_Break_plain_glass::Tick` (`Game.exe` RVA `0x1611b0`, `VE_BreakageGlass.cpp:260`).
    pub fn tick(&mut self, time: u32, scene: &mut SceneStore, rng: &mut MsvcRng) {
        let time = time.clamp(1, 83);
        let t = (time as f32) * 0.001;
        let mut i = self.dices.len();
        while i > 0 {
            i -= 1;
            let mut dead = 0usize;
            let num_objs = self.dices[i].num_objs.min(self.dices[i].objs.len());
            for j in (0..num_objs).rev() {
                let obj = &mut self.dices[i].objs[j];
                if obj.active {
                    let Some(frm) = obj.frame else {
                        obj.active = false;
                        continue;
                    };
                    if obj.falling {
                        obj.velocity = obj.velocity.add(self.gravity.scale(t));
                        if !obj.velocity.is_finite() || obj.velocity.y < -50.0 {
                            obj.active = false;
                            continue;
                        }
                        let move_delta = obj.velocity.scale(t);
                        let mut pos = scene.frames.get(frm).map(|f| f.pos).unwrap_or(Vec3::ZERO);
                        if !obj.ground_tested && obj.velocity.y < 0.0 {
                            obj.ground = pos.add(Vec3::new(0.0, -10000.0, 0.0));
                            obj.ground_normal = Vec3::new(0.0, 1.0, 0.0);
                            scene.test_line_v(
                                pos,
                                Vec3::new(0.0, -500.0, 0.0),
                                &mut obj.ground,
                                &mut obj.ground_normal,
                                SHARD_COLL_FLAGS,
                                0,
                            );
                            obj.ground.y += 0.05;
                            obj.ground_tested = true;
                        }
                        pos = pos.add(move_delta);
                        let dist = pos.distance_to_plane(obj.ground, obj.ground_normal);
                        if dist < 0.0 {
                            let mut speed = obj.velocity.magnitude();
                            let pl = Plane {
                                normal: obj.ground_normal,
                                d: -obj.ground.dot(obj.ground_normal),
                            };
                            let from = pos.add(pl.normal.scale(dist * -2.0));
                            let dir = pl.normal.scale(dist * 3.0);
                            if let Some(hit_pos) = pl.intersection(from, dir) {
                                pos = hit_pos;
                            }
                            pos = pos.add(pl.normal.scale(0.02));
                            if speed < 2.0 {
                                scene.set_frame_pos(frm, pos);
                                obj.falling = false;
                                continue;
                            }
                            speed *= 0.4;
                            let mut vel = obj.ground_normal;
                            let a = Vec3::new(vel.x, vel.z, -vel.y)
                                .scale(((rng.next_rand() % 200) as f32 - 100.0) * 0.01);
                            let b = Vec3::new(vel.z, vel.y, -vel.x)
                                .scale(((rng.next_rand() % 200) as f32 - 100.0) * 0.01);
                            vel = vel.add(a.add(b));
                            vel.normalize();
                            vel = vel.scale(speed);
                            obj.velocity = vel;
                            obj.ground_tested = false;
                        }
                        obj.roll += t * obj.roll_speed;
                        let cur_dir = scene
                            .frames
                            .get(frm)
                            .map(|f| f.dir)
                            .unwrap_or(Vec3::new(0.0, 0.0, 1.0));
                        scene.set_frame_dir(frm, cur_dir, obj.roll);
                        scene.set_frame_pos(frm, pos);
                        scene.set_frame_sector(frm);
                        scene.update_frame(frm);
                    } else {
                        let cur_pos = scene.frames.get(frm).map(|f| f.pos).unwrap_or(Vec3::ZERO);
                        obj.ground = cur_pos.add(Vec3::new(0.0, -10000.0, 0.0));
                        scene.test_line_v(
                            cur_pos.add(Vec3::new(0.0, 0.1, 0.0)),
                            Vec3::new(0.0, -500.0, 0.0),
                            &mut obj.ground,
                            &mut obj.ground_normal,
                            SHARD_COLL_FLAGS,
                            0,
                        );
                        scene.set_frame_pos(frm, obj.ground.add(Vec3::new(0.0, 0.05, 0.0)));
                        scene.set_frame_sector(frm);
                        scene.set_frame_dir(frm, obj.ground_normal, 0.0);
                        scene.update_frame(frm);
                        obj.active = false;
                    }
                } else {
                    dead = dead.saturating_add(1);
                }
            }

            if dead == num_objs {
                prepare_glass_single_object(&mut self.dices[i], scene);
                let pool_cap = self.pool_size.min(self.pool.len());
                if pool_cap > 0 {
                    self.pool_last = if self.pool_last >= pool_cap {
                        0
                    } else {
                        (self.pool_last + 1) % pool_cap
                    };
                    let slot = self.pool_last;
                    self.pool[slot].release_contents(scene);
                    let finished = self.dices.swap_remove(i);
                    self.pool[slot].assign_from(&finished);
                } else {
                    let mut finished = self.dices.swap_remove(i);
                    finished.release_contents(scene);
                }
            }
        }
    }

    /// Cuts a visual object's mesh into shards (`C_Break_plain_glass::CutMesh`).
    fn cut_mesh(
        frm: FrameId,
        faces: &mut Vec<TriFace>,
        verts: &mut Vec<Vertex>,
        mat: MaterialId,
        m: &Mat4,
        scene: &mut SceneStore,
        rng: &mut MsvcRng,
    ) -> bool {
        let Some((src_verts, src_faces, src_mat)) = scene
            .frames
            .get(frm)
            .and_then(|f| f.mesh)
            .and_then(|mid| scene.meshes.get(mid))
            .and_then(|mesh| mesh.lods.first())
            .and_then(|lod| {
                lod.fgroups
                    .first()
                    .map(|fg| (lod.vertices.clone(), fg.faces.clone(), fg.material))
            })
        else {
            return false;
        };
        if src_faces.is_empty() || src_verts.is_empty() {
            return false;
        }
        if let Some(sm) = src_mat {
            scene.duplicate_material(mat, sm);
        }
        let first_vi = src_faces[0].vi[0] as usize;
        if first_vi >= src_verts.len() {
            return false;
        }
        let ref_normal = src_verts[first_vi].normal;
        let mut selected = Vec::new();
        for (idx, face) in src_faces.iter().enumerate() {
            let v0 = face.vi[0] as usize;
            let v1 = face.vi[1] as usize;
            let v2 = face.vi[2] as usize;
            if v0 >= src_verts.len() || v1 >= src_verts.len() || v2 >= src_verts.len() {
                continue;
            }
            if src_verts[v0].normal.dot(ref_normal) > 0.0 {
                selected.push(idx);
            }
        }
        if selected.is_empty() {
            return false;
        }
        for &src_idx in &selected {
            if verts.len().saturating_add(3) > u16::MAX as usize {
                break;
            }
            let Ok(base) = u16::try_from(verts.len()) else {
                break;
            };
            if base > u16::MAX - 2 {
                break;
            }
            let sf = src_faces[src_idx];
            verts.push(src_verts[sf.vi[0] as usize]);
            verts.push(src_verts[sf.vi[1] as usize]);
            verts.push(src_verts[sf.vi[2] as usize]);
            faces.push(TriFace::new(base, base + 1, base + 2));
        }
        if faces.is_empty() {
            return false;
        }
        for v in verts.iter_mut().rev() {
            v.pos = v.pos.mul_matrix(m);
            let _ = v.normal.rotate_by_matrix(m);
        }

        let mut iter_count = 0usize;
        loop {
            if iter_count >= MAX_CUT_ITERATIONS {
                break;
            }
            iter_count += 1;
            let mut cut = false;
            for i in (0..faces.len()).rev() {
                if faces.len() > MAX_GLASS_FACES || verts.len() >= u16::MAX as usize {
                    break;
                }
                let face = faces[i];
                let a = verts[face.vi[0] as usize].pos;
                let b = verts[face.vi[1] as usize].pos;
                let c = verts[face.vi[2] as usize].pos;
                let l1 = a.sub(b).magnitude();
                let l2 = b.sub(c).magnitude();
                let l3 = c.sub(a).magnitude();
                if l2 + l3 + l1 > 0.7 {
                    let mut longest = 2;
                    if l1 > l2 {
                        if l1 > l3 {
                            longest = 0;
                        }
                    } else if l2 > l3 {
                        longest = 1;
                    }
                    let t = ((rng.next_rand() % 100) as f32 * 0.01) * 0.5 + 0.25;
                    let new_vi = verts.len() as u16;
                    let (nv, f1, f2) = match longest {
                        0 => {
                            let v0 = verts[face.vi[0] as usize];
                            let v1 = verts[face.vi[1] as usize];
                            let nv = Vertex {
                                pos: a.add(b.sub(a).scale(t)),
                                normal: v0.normal.add(v1.normal).normalized(),
                                tex: Vec2::new(
                                    (v1.tex.u - v0.tex.u) * t + v0.tex.u,
                                    (v1.tex.v - v0.tex.v) * t + v0.tex.v,
                                ),
                            };
                            (
                                nv,
                                TriFace::new(face.vi[0], new_vi, face.vi[2]),
                                TriFace::new(new_vi, face.vi[1], face.vi[2]),
                            )
                        }
                        1 => {
                            let v1 = verts[face.vi[1] as usize];
                            let v2 = verts[face.vi[2] as usize];
                            let nv = Vertex {
                                pos: b.add(c.sub(b).scale(t)),
                                normal: v1.normal.add(v2.normal).normalized(),
                                tex: Vec2::new(
                                    (v2.tex.u - v1.tex.u) * t + v1.tex.u,
                                    (v2.tex.v - v1.tex.v) * t + v1.tex.v,
                                ),
                            };
                            (
                                nv,
                                TriFace::new(face.vi[0], face.vi[1], new_vi),
                                TriFace::new(new_vi, face.vi[2], face.vi[0]),
                            )
                        }
                        _ => {
                            let v2 = verts[face.vi[2] as usize];
                            let v0 = verts[face.vi[0] as usize];
                            let nv = Vertex {
                                pos: c.add(a.sub(c).scale(t)),
                                normal: v2.normal.add(v0.normal).normalized(),
                                tex: Vec2::new(
                                    (v0.tex.u - v2.tex.u) * t + v2.tex.u,
                                    (v0.tex.v - v2.tex.v) * t + v2.tex.v,
                                ),
                            };
                            (
                                nv,
                                TriFace::new(face.vi[0], face.vi[1], new_vi),
                                TriFace::new(face.vi[1], face.vi[2], new_vi),
                            )
                        }
                    };
                    faces.push(f1);
                    faces[i] = f2;
                    verts.push(nv);
                    cut = true;
                }
            }
            if faces.len() > MAX_GLASS_FACES || !cut {
                break;
            }
        }
        true
    }

    /// `C_Break_plain_glass::BreakGlass` (`Game.exe` RVA `0x162170`,
    /// `VE_BreakageGlass.cpp:388`).
    pub fn break_glass(
        &mut self,
        frm: FrameId,
        dir: Option<Vec3>,
        sound: &str,
        keep_frame: bool,
        scene: &mut SceneStore,
        rng: &mut MsvcRng,
    ) {
        let Some((frame_type, visual_type, m)) = scene
            .frames
            .get(frm)
            .map(|f| (f.frame_type, f.visual_type, f.matrix))
        else {
            return;
        };
        if frame_type != FRAME_VISUAL || visual_type != I3D_VISUAL_OBJECT {
            return;
        }
        if keep_frame {
            self.frames.push(frm);
            scene.add_ref_frame(frm);
        }
        scene.set_frame_on(frm, false);

        let pos = m.row_vec3(3);
        let mut ground = pos.add(Vec3::new(0.0, -10000.0, 0.0));
        let mut normal = Vec3::new(0.0, 1.0, 0.0);
        let down = Vec3::new(0.0, -500.0, 0.0);
        scene.test_line_v(pos, down, &mut ground, &mut normal, SHARD_COLL_FLAGS, 0);
        ground.y += 0.05;

        let mut verts = Vec::new();
        let mut faces = Vec::new();
        let mat = scene.create_material();
        if !Self::cut_mesh(frm, &mut faces, &mut verts, mat, &m, scene, rng) {
            scene.release_material(mat);
            return;
        }

        let num_objs = faces.len();
        let mut objs = vec![GlassDiceObj::default(); num_objs];
        let primary = scene.primary_sector;
        for i in (0..num_objs).rev() {
            let vis = scene.create_visual_object("GlassShard");
            scene.link_frame(vis, primary);
            scene.update_frame(vis);
            if !self.prepare_object(i, &faces, &verts, mat, vis, scene) {
                scene.release_material(mat);
                return;
            }
            objs[i].frame = Some(vis);
            objs[i].velocity = Vec3::ZERO;
            if let Some(d) = dir {
                if d.is_finite() {
                    let f = ((rng.next_rand() % 100) - 20) as f32 * 0.01;
                    objs[i].velocity = d.scale(f);
                }
            }
            objs[i].roll = 0.0;
            objs[i].roll_speed = ((rng.next_rand() % 120) + 20) as f32 * 0.1;
            objs[i].active = true;
            objs[i].falling = true;
            objs[i].ground_tested = true;
            objs[i].ground_normal = normal;
            objs[i].ground = ground;
            if let Some(vf) = scene.frames.get_mut(vis) {
                vf.debustized = true;
                vf.on = true;
            }
            scene.set_frame_sector(vis);
            scene.update_frame(vis);
        }

        scene.release_material(mat);
        self.dices.push(GlassDice {
            frames: Vec::new(),
            objs,
            num_objs,
        });
        let world_pos = scene.frames.get(frm).map(|f| f.pos).unwrap_or(Vec3::ZERO);
        scene.played_sounds.push(SoundEvent {
            file: sound.to_string(),
            sound_type: I3DSOUND_POINT,
            pos: world_pos,
            range_near: 1.0,
            range_far: 25.0,
            volume: 1.0,
            looped: false,
            fade: 0.001,
        });
    }

    /// `C_Break_plain_glass::PrepareObject` (`Game.exe` RVA `0x163610`,
    /// `VE_BreakageGlass.cpp:576`).
    ///
    /// Builds a double-sided single-shard mesh centered at triangle `num` and
    /// oriented along its face normal.
    pub fn prepare_object(
        &self,
        num: usize,
        faces: &[TriFace],
        verts: &[Vertex],
        mat: MaterialId,
        obj: FrameId,
        scene: &mut SceneStore,
    ) -> bool {
        let Some(face) = faces.get(num) else {
            return false;
        };
        let i0 = face.vi[0] as usize;
        let i1 = face.vi[1] as usize;
        let i2 = face.vi[2] as usize;
        if i0 >= verts.len() || i1 >= verts.len() || i2 >= verts.len() || obj >= scene.frames.len()
        {
            return false;
        }
        let mut v = [Vertex::default(); 6];
        v[0] = verts[i0];
        v[1] = verts[i1];
        v[2] = verts[i2];

        let center = v[0].pos.add(v[1].pos).add(v[2].pos).scale(1.0 / 3.0);
        let normal = v[0]
            .pos
            .sub(v[1].pos)
            .cross(v[2].pos.sub(v[1].pos))
            .normalized();
        scene.set_frame_pos(obj, center);
        scene.set_frame_dir(obj, normal, 0.0);

        let mut inv = scene.frames[obj].matrix;
        if inv.invert() {
            for vert in &mut v[0..3] {
                vert.pos = vert.pos.mul_matrix(&inv);
                vert.normal = vert.normal.rotate_by_matrix(&inv);
            }
        }
        v[3] = v[0];
        v[3].normal = v[3].normal.scale(-1.0);
        v[4] = v[2];
        v[4].normal = v[4].normal.scale(-1.0);
        v[5] = v[1];
        v[5].normal = v[5].normal.scale(-1.0);

        let fg = FaceGroup {
            material: Some(mat),
            faces: vec![TriFace::new(0, 1, 2), TriFace::new(3, 4, 5)],
        };
        let mut level = MeshLevel {
            vertices: v.to_vec(),
            fgroups: vec![fg],
            mesh_flags: 0,
            bbox: BBox::default(),
            ref_count: 1,
        };
        level.mesh_flags &= !MESHF_ENVMAP;
        level.update_bbox();

        let mesh_id = scene.create_mesh();
        scene.meshes[mesh_id].lods.push(level);
        scene.meshes[mesh_id].bound_updated = true;
        scene.frames[obj].mesh = Some(mesh_id);
        scene.frames[obj].vertices_updated = true;
        true
    }
}

// ===========================================================================
// GROUP 5: Explosion Debris & Flashes (game/vehicles/VE_Debris.cpp - 3 fns)
// ===========================================================================

/// Debris particle (`S_DEBRIS`, `VE_Debris.h`).
#[derive(Debug, Clone, PartialEq)]
pub struct DebrisPiece {
    pub frame: Option<FrameId>,
    pub velocity: Vec3,
    pub roll: f32,
    pub roll_speed: f32,
    pub alive: bool,
}

/// Explosion spark/flash line (`S_FLASH`, `VE_Debris.h`).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct DebrisFlash {
    pub head_speed: Vec3,
    pub tail_speed: Vec3,
    pub drift: Vec3,
    pub head: Vec3,
    pub tail: Vec3,
    pub time: f32,
    pub life_time: f32,
}

/// Parameters for `C_Debris::GenerateFlash` (`S_FLASH_INIT`, `VE_Debris.h`).
#[derive(Debug, Clone, Copy, PartialEq)]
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

/// Debris & flash effect manager (`C_Debris`, `VE_Debris.h`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct DebrisSystem {
    pub debris: Vec<DebrisPiece>,
    pub flashes: Vec<DebrisFlash>,
    pub gravity: Vec3,
}

impl DebrisSystem {
    /// `C_Debris::GenerateDebris` (`Game.exe` `0x565060`, `VE_Debris.cpp:101`).
    ///
    /// Spawns `num` tumbling triangle debris pieces at `pos`, facing opposite
    /// the active camera direction, with alternating `roll_speed` sign
    /// (`11.309733 * (rand/32767 + 0.7)` vs `-11.309733 * (rand/32767 - 0.7)`),
    /// velocity lateral spread using the original `32766.0` divisor, and early
    /// return if visual frame creation or `prepare_object` fails.
    #[allow(clippy::too_many_arguments)]
    pub fn generate_debris(
        &mut self,
        pos: Vec3,
        num: i32,
        size: f32,
        speed: f32,
        time: f32,
        color: Option<Vec3>,
        scene: &mut SceneStore,
        rng: &mut MsvcRng,
    ) {
        if num <= 0 || !pos.is_finite() || !speed.is_finite() || !time.is_finite() {
            return;
        }
        let count = (num as usize).min(MAX_DEBRIS_BATCH);
        let mut side = true;
        for _ in 0..count {
            if self.debris.len() >= MAX_DEBRIS {
                break;
            }
            let Some(frame) = scene.try_create_visual_object("Debris") else {
                return;
            };
            if let Some(f) = scene.frames.get_mut(frame) {
                f.debustized = true;
            }
            let piece_size = (rng.next_rand() as f32 * (0.3 / 32767.0) + 0.7) * size;
            if !self.prepare_object(frame, piece_size, color, scene) {
                return;
            }
            scene.set_frame_pos(frame, pos);
            let cam_dir = scene.active_camera_dir;
            scene.set_frame_dir(frame, cam_dir.scale(-1.0), 0.0);
            let world_pos = scene
                .frames
                .get(frame)
                .map(|f| f.matrix.row_vec3(3))
                .unwrap_or(pos);
            scene.set_frame_sector_pos(frame, world_pos);
            scene.set_frame_on(frame, true);
            scene.update_frame(frame);

            let mut roll_speed = if side {
                11.309733_f32 * (rng.next_rand() as f32 / 32767.0 + 0.7)
            } else {
                -11.309733_f32 * (rng.next_rand() as f32 / 32767.0 - 0.7)
            };
            if !roll_speed.is_finite() {
                roll_speed = 0.0;
            }
            side = !side;

            let vx = (rng.next_rand() as f32 * (2.0 / 32766.0) - 1.0) * speed;
            let vz = (rng.next_rand() as f32 * (2.0 / 32766.0) - 1.0) * speed;
            let mut velocity = Vec3::new(vx, 1.0, vz);
            velocity.normalize();
            let rand_unit = rng.next_rand() as f32 / 32767.0;
            velocity = velocity.scale((rand_unit * 0.3 + 0.7) * time);
            if !velocity.is_finite() {
                velocity = Vec3::ZERO;
            }

            self.debris.push(DebrisPiece {
                frame: Some(frame),
                velocity,
                roll: 0.0,
                roll_speed,
                alive: true,
            });
        }
    }

    /// `C_Debris::GenerateFlash` (`Game.exe` RVA `0x165720`, `VE_Debris.cpp:151`).
    pub fn generate_flash(&mut self, init: &FlashInit, rng: &mut MsvcRng) {
        if init.count <= 0
            || !init.pos.is_finite()
            || !init.dir.is_finite()
            || !init.dir_spread.is_finite()
            || !init.pos_spread.is_finite()
            || !init.speed_min.is_finite()
            || !init.speed_max.is_finite()
            || !init.time_min.is_finite()
            || !init.time_max.is_finite()
        {
            return;
        }
        let drift_vec = match init.drift {
            Some(d) if d.is_finite() => d,
            _ => Vec3::ZERO,
        };
        let mut d = init.dir;
        if d.x.abs() < 0.001 {
            d.x = 0.0;
        }
        if d.y.abs() < 0.001 {
            d.y = 0.0;
        }
        if d.z.abs() < 0.001 {
            d.z = 0.0;
        }
        let mut a = Vec3::new(-d.y, d.x, d.z);
        if a == d {
            a = Vec3::new(-d.z, d.y, d.x);
        }
        let mut b = Vec3::new(d.x, -d.z, d.y);
        if b == d || b == a {
            b = Vec3::new(-d.z, d.y, d.x);
        }
        let speed_range = init.speed_max - init.speed_min;
        let time_range = init.time_max - init.time_min;
        if !speed_range.is_finite() || !time_range.is_finite() {
            return;
        }
        let count = (init.count as usize).min(MAX_FLASH_BATCH);

        for _ in 0..count {
            if self.flashes.len() >= MAX_FLASHES {
                break;
            }
            let mut head = init.pos;
            let f1 = ((rng.next_rand() % 200) - 100) as f32 * 0.01 * init.pos_spread;
            head = head.add(b.scale(f1));
            let f2 = ((rng.next_rand() % 200) - 100) as f32 * 0.01 * init.pos_spread;
            head = head.add(a.scale(f2));

            let mut head_speed = d;
            let f3 = ((rng.next_rand() % 200) - 100) as f32 * 0.01 * init.dir_spread;
            head_speed = head_speed.add(b.scale(f3));
            let f4 = ((rng.next_rand() % 200) - 100) as f32 * 0.01 * init.dir_spread;
            head_speed = head_speed.add(a.scale(f4));
            head_speed.normalize();
            // Faithful to Game.exe integer division `(rand() % 100 / 100)`.
            let speed_factor = ((rng.next_rand() % 100) / 100) as f32;
            let speed = speed_factor * speed_range + init.speed_min;
            head_speed = head_speed.scale(speed);

            let life_time = init.time_min + (rng.next_rand() % 100) as f32 * time_range * 0.01;
            if !head.is_finite() || !head_speed.is_finite() || !life_time.is_finite() {
                continue;
            }
            self.flashes.push(DebrisFlash {
                head_speed,
                tail_speed: head_speed,
                drift: drift_vec,
                head,
                tail: init.pos,
                time: 0.0,
                life_time,
            });
        }
    }

    /// `C_Debris::PrepareObject` (`Game.exe` RVA `0x165d30`, `VE_Debris.cpp:201`).
    ///
    /// Builds a double-sided triangle debris mesh of radius `size` colored by
    /// `color` (or `(0.1, 0.1, 0.1)` grey when `None`).
    pub fn prepare_object(
        &self,
        obj: FrameId,
        size: f32,
        color: Option<Vec3>,
        scene: &mut SceneStore,
    ) -> bool {
        if scene.fail_debris_prepare || !size.is_finite() || obj >= scene.frames.len() {
            return false;
        }
        let mat_color = match color {
            Some(c) if c.is_finite() => c,
            Some(_) => return false,
            None => Vec3::new(0.1, 0.1, 0.1),
        };
        let mat = scene.create_material();
        scene.materials[mat].ambient = mat_color;
        scene.materials[mat].diffuse = mat_color;
        let fg = FaceGroup {
            material: Some(mat),
            faces: vec![TriFace::new(0, 1, 2), TriFace::new(3, 4, 5)],
        };
        scene.release_material(mat);

        let verts = vec![
            Vertex {
                pos: Vec3::new(0.0, 1.0, 0.0).scale(size),
                normal: Vec3::new(0.0, 0.0, -1.0),
                tex: Vec2::default(),
            },
            Vertex {
                pos: Vec3::new(-0.707, -0.707, 0.0).scale(size),
                normal: Vec3::new(0.0, 0.0, -1.0),
                tex: Vec2::default(),
            },
            Vertex {
                pos: Vec3::new(0.707, -0.707, 0.0).scale(size),
                normal: Vec3::new(0.0, 0.0, -1.0),
                tex: Vec2::default(),
            },
            Vertex {
                pos: Vec3::new(0.0, 1.0, 0.0).scale(size),
                normal: Vec3::new(0.0, 0.0, 1.0),
                tex: Vec2::default(),
            },
            Vertex {
                pos: Vec3::new(0.707, -0.707, 0.0).scale(size),
                normal: Vec3::new(0.0, 0.0, 1.0),
                tex: Vec2::default(),
            },
            Vertex {
                pos: Vec3::new(-0.707, -0.707, 0.0).scale(size),
                normal: Vec3::new(0.0, 0.0, 1.0),
                tex: Vec2::default(),
            },
        ];

        let mut level = MeshLevel {
            vertices: verts,
            fgroups: vec![fg],
            mesh_flags: 0,
            bbox: BBox::default(),
            ref_count: 1,
        };
        level.update_bbox();

        let mesh_id = scene.create_mesh();
        scene.meshes[mesh_id].lods.push(level);
        scene.meshes[mesh_id].bound_updated = true;
        scene.frames[obj].mesh = Some(mesh_id);
        scene.frames[obj].vertices_updated = true;
        true
    }
}

// ===========================================================================
// GROUP 6: Racing Optimal Path Segment (C_racing_optimal_path.cpp - 1 fn)
// ===========================================================================

/// Circuit optimal-path segment (`C_racing_osegment`, `ui/racing.h`).
#[derive(Debug, Clone, PartialEq)]
pub struct RacingOSegment {
    pub pos: OSegmentPosArray,
    pub width: OSegmentWidthArray,
    pub count: u32,
    pub time: u32,
}

impl Default for RacingOSegment {
    fn default() -> Self {
        Self::new()
    }
}

impl RacingOSegment {
    /// `C_racing_osegment::C_racing_osegment` (`Game.exe` RVA `0x81930`,
    /// `C_racing_optimal_path.cpp:15`).
    pub fn new() -> Self {
        Self {
            pos: [Vec3::ZERO; 10],
            width: [0.0; 10],
            count: 0,
            time: u32::MAX,
        }
    }
}

// ===========================================================================
// GROUP 7: Console UI (game/ui/console.cpp - 5 functions)
// ===========================================================================

/// Font character glyph metric (`S_font_char`, `ui/console.h`).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct FontChar {
    pub left: f32,
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
    pub width: f32,
}

/// Transformed lit screen vertex (`TLVERTEX`, `console.cpp`).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct TlVertex {
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub rhw: f32,
    pub color: u32,
    pub u: f32,
    pub v: f32,
}

/// Console text line (`S_console_line`, `ui/console.h`).
#[derive(Debug, Clone, PartialEq)]
pub struct ConsoleLine {
    pub text: String,
    pub r: i32,
    pub g: i32,
    pub b: i32,
    pub id: i32,
    pub x: f32,
    pub y: f32,
}

impl ConsoleLine {
    pub fn new(text: &str) -> Self {
        Self {
            text: text.to_string(),
            r: -1,
            g: -1,
            b: -1,
            id: -1,
            x: -1.0,
            y: -1.0,
        }
    }
}

/// Console rendering context holding screen dimensions, font table, and draw batches.
#[derive(Debug, Clone)]
pub struct ConsoleRenderCtx {
    pub scrn_sx: i32,
    pub scrn_sy: i32,
    pub font_table: FontCharTable,
    pub pending_verts: Vec<TlVertex>,
    pub draw_batches: Vec<Vec<TlVertex>>,
}

impl ConsoleRenderCtx {
    pub fn new(scrn_sx: i32, scrn_sy: i32) -> Self {
        Self {
            scrn_sx,
            scrn_sy,
            font_table: [FontChar::default(); 256],
            pending_verts: Vec::with_capacity(CONSOLE_MAX_VERTS),
            draw_batches: Vec::new(),
        }
    }

    pub fn flush(&mut self) {
        if !self.pending_verts.is_empty() {
            let batch = std::mem::take(&mut self.pending_verts);
            self.draw_batches.push(batch);
        }
    }

    fn push_char_vertex(&mut self, x: f32, y: f32, color: u32, u: f32, v: f32) {
        self.pending_verts.push(TlVertex {
            x,
            y,
            z: 0.0,
            rhw: 1.0,
            color,
            u,
            v,
        });
    }
}

/// On-screen text console (`C_console`, `ui/console.h`).
#[derive(Debug, Clone, PartialEq)]
pub struct Console {
    pub text_lines: Vec<ConsoleLine>,
    pub r: i32,
    pub g: i32,
    pub b: i32,
    pub x: f32,
    pub y: f32,
    pub sx: f32,
    pub sy: f32,
    pub lines: i32,
    pub time: i32,
    pub elapsed: u32,
    pub upwards: bool,
    pub right_aligned: bool,
    pub reversed: bool,
}

impl Default for Console {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for Console {
    fn drop(&mut self) {
        self.clear();
    }
}

impl Console {
    /// `C_console::C_console` (`Game.exe` RVA `0xf5e20`, `console.cpp:44`).
    pub fn new() -> Self {
        Self {
            text_lines: Vec::new(),
            r: 0xff,
            g: 0xff,
            b: 0xff,
            x: 0.1,
            y: 0.1,
            sx: 0.1,
            sy: 0.11,
            lines: 100,
            time: 1000,
            elapsed: 0,
            upwards: false,
            right_aligned: false,
            reversed: false,
        }
    }

    /// `C_console::~C_console` (`Game.exe` RVA `0xf5e80`, `console.cpp:61`).
    pub fn destroy(&mut self) {
        self.clear();
    }

    /// `C_console::Clear` (`Game.exe` RVA `0xf5ed0`, `console.cpp:67`).
    pub fn clear(&mut self) {
        self.text_lines.clear();
        self.elapsed = 0;
    }

    /// `C_console::Tick` (`Game.exe` RVA `0xf5f50`, `console.cpp:78`).
    pub fn tick(&mut self, time: u32) {
        if !self.text_lines.is_empty() && self.lines > 0 {
            let rate = (self.text_lines.len() as f32 / self.lines as f32) * 10.0 + 1.0;
            let inc = (time as f64) * (rate as f64);
            if inc.is_finite() && inc > 0.0 {
                let inc_u32 = if inc >= u32::MAX as f64 {
                    u32::MAX
                } else {
                    inc as u32
                };
                self.elapsed = self.elapsed.saturating_add(inc_u32);
            }
        }
        if self.time <= 0 {
            return;
        }
        let line_time = self.time as u32;
        let mut steps = 0usize;
        while self.elapsed > line_time && steps < MAX_CONSOLE_TICK_STEPS {
            self.elapsed -= line_time;
            if !self.text_lines.is_empty() {
                self.text_lines.remove(0);
            }
            steps += 1;
        }
    }

    /// `C_console::Render` (`Game.exe` RVA `0xf6040`, `console.cpp:116`).
    pub fn render(&self, ctx: &mut ConsoleRenderCtx) {
        if !self.x.is_finite()
            || !self.y.is_finite()
            || !self.sx.is_finite()
            || !self.sy.is_finite()
            || ctx.scrn_sx <= 0
            || ctx.scrn_sy <= 0
        {
            return;
        }
        let base_x = (ctx.scrn_sx as f32 * self.x) as i32;
        let scrn_sy = ctx.scrn_sy as f32;
        let size = scrn_sy * self.sx;
        if !size.is_finite() {
            return;
        }
        let mut line_y = if self.upwards {
            self.y - self.sy
        } else {
            self.y
        };
        let count = self.text_lines.len();
        let mut idx: isize = if self.reversed { count as isize - 1 } else { 0 };
        let end: isize = if self.reversed { -1 } else { count as isize };
        let step: isize = if self.reversed { -1 } else { 1 };

        while idx != end {
            let line = &self.text_lines[idx as usize];
            idx += step;
            if !line_y.is_finite() || line_y >= 1.0 || line_y <= 0.0 {
                continue;
            }
            let bytes = line.text.as_bytes();
            let len = bytes.len();
            let r = if line.r == -1 { self.r } else { line.r } as u32 & 0xff;
            let g = if line.g == -1 { self.g } else { line.g } as u32 & 0xff;
            let b = if line.b == -1 { self.b } else { line.b } as u32 & 0xff;
            let color = 0xff00_0000u32 | (r << 16) | (g << 8) | b;

            if ctx
                .pending_verts
                .len()
                .saturating_add(len.saturating_mul(6))
                > CONSOLE_MAX_VERTS
            {
                ctx.flush();
            }

            let mut cx = base_x;
            let mut cy = line_y * scrn_sy;
            let mut advance = true;
            if line.x.is_finite() && line.y.is_finite() && line.x > 0.0 {
                advance = false;
                cx = (ctx.scrn_sx as f32 * line.x) as i32;
                cy = scrn_sy * line.y;
            }

            let mut j: isize = if self.right_aligned {
                len as isize - 1
            } else {
                0
            };
            while j >= 0 && (j as usize) < len {
                let c = bytes[j as usize] as usize;
                let glyph = ctx.font_table[c];
                let width_px = size * glyph.width;
                if !glyph.width.is_finite() || !width_px.is_finite() || width_px == 0.0 {
                    let gap = (size as f64 * 0.4) as i32;
                    if self.right_aligned {
                        cx = cx.saturating_sub(gap);
                    } else {
                        cx = cx.saturating_add(gap);
                    }
                } else {
                    if ctx.pending_verts.len().saturating_add(6) > CONSOLE_MAX_VERTS {
                        ctx.flush();
                    }
                    let w = width_px as i32;
                    if self.right_aligned {
                        cx = cx.saturating_sub(w);
                    }
                    let x0 = cx as f32;
                    let x1 = cx.saturating_add(w) as f32;
                    let y0 = cy;
                    let y1 = cy + size;
                    if y0.is_finite()
                        && y1.is_finite()
                        && glyph.left.is_finite()
                        && glyph.top.is_finite()
                        && glyph.right.is_finite()
                        && glyph.bottom.is_finite()
                    {
                        ctx.push_char_vertex(x0, y0, color, glyph.left, glyph.top);
                        ctx.push_char_vertex(x1, y1, color, glyph.right, glyph.bottom);
                        ctx.push_char_vertex(x0, y1, color, glyph.left, glyph.bottom);
                        ctx.push_char_vertex(x0, y0, color, glyph.left, glyph.top);
                        ctx.push_char_vertex(x1, y0, color, glyph.right, glyph.top);
                        ctx.push_char_vertex(x1, y1, color, glyph.right, glyph.bottom);
                    }
                    if !self.right_aligned {
                        cx = cx.saturating_add(w);
                    }
                }
                if self.right_aligned {
                    j -= 1;
                } else {
                    j += 1;
                }
            }

            if advance {
                if self.upwards {
                    line_y -= self.sy;
                } else {
                    line_y += self.sy;
                }
            }
        }
        if !ctx.pending_verts.is_empty() {
            ctx.flush();
        }
    }
}

// ===========================================================================
// GROUP 8: Enabled Cars Bitset (game/ui/g_loadsave.cpp - 1 function)
// ===========================================================================

/// Profile enabled-cars bitset (`G_EnabledCars`, `ui/g_loadsave.h`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct EnabledCars {
    pub cars: EnabledCarBits,
    pub level_cars: [EnabledCarBits; 3],
}

impl EnabledCars {
    /// `G_EnabledCars::HaveCar` (`Game.exe` RVA `0x20a250`, `g_loadsave.cpp:2079`).
    pub fn have_car(&self, car: u32, by_level: bool) -> bool {
        let index = car & CAR_INDEX_MASK;
        let word = (index >> 5) as usize;
        if word >= 4 {
            return false;
        }
        let mask = 1u32 << (index & 31);
        if by_level {
            let level = (car >> CAR_LEVEL_SHIFT) & 0xff;
            match level {
                0 => (self.level_cars[0][word] & mask) != 0,
                1 => (self.level_cars[1][word] & mask) != 0,
                2 => (self.level_cars[2][word] & mask) != 0,
                _ => false,
            }
        } else {
            (self.cars[word] & mask) != 0
        }
    }
}

// ===========================================================================
// GROUP 9: Carcyclopedia Menu (game/ui/g_m_carc.cpp - 5 functions)
// ===========================================================================

/// Car database entry used by `GM_Carcyclopedia`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CarDbEntry {
    pub id: u32,
    pub name: String,
    pub model_base: String,
    pub max_color: u32,
    pub second_name_ids: Vec<u32>,
    pub description_text_id: Option<u32>,
}

/// Car database adapter for `GM_Carcyclopedia`.
#[derive(Debug, Clone, Default)]
pub struct CarDatabase {
    pub entries: BTreeMap<u32, CarDbEntry>,
    pub details_loaded: bool,
    pub unload_calls: u32,
}

impl CarDatabase {
    pub fn unload_details(&mut self) {
        self.details_loaded = false;
        self.unload_calls = self.unload_calls.saturating_add(1);
    }

    pub fn get_car_max_color(&self, car: u32) -> u32 {
        self.entries
            .get(&(car & CAR_INDEX_MASK))
            .map(|e| e.max_color)
            .unwrap_or(0)
    }

    pub fn get_id_by_params(&self, car: u32, level: u32, color: u32) -> u32 {
        (car & CAR_INDEX_MASK) | ((level & 0xff) << 16) | ((color & 0xff) << 24)
    }

    pub fn get_car_name(&self, car: u32) -> &str {
        self.entries
            .get(&(car & CAR_INDEX_MASK))
            .map(|e| e.name.as_str())
            .unwrap_or("Spatny c|p-index.def")
    }

    pub fn get_car_second_name(&self, car: u32, color: u32) -> u32 {
        let Some(entry) = self.entries.get(&(car & CAR_INDEX_MASK)) else {
            return 0;
        };
        entry
            .second_name_ids
            .get(color as usize)
            .copied()
            .unwrap_or(0)
    }

    pub fn get_car_details_text_id(&self, car: u32) -> Option<u32> {
        self.entries
            .get(&(car & CAR_INDEX_MASK))
            .and_then(|e| e.description_text_id)
    }

    pub fn get_car_model(&self, car: u32, second: bool) -> String {
        let idx = car & CAR_INDEX_MASK;
        let variant = ((car >> 24) & 0xff) + if second { 10 } else { 0 };
        let base = self
            .entries
            .get(&idx)
            .map(|e| e.model_base.as_str())
            .unwrap_or("none");
        format!("{}{:02}.i3d", base, variant)
    }
}

/// Camera mode stack adapter for `GM_Carcyclopedia::OnClose`.
#[derive(Debug, Clone, Default)]
pub struct CameraModeStack {
    pub pop_calls: Vec<bool>,
}

impl CameraModeStack {
    pub fn pop_mode(&mut self, immediate: bool) {
        self.pop_calls.push(immediate);
    }
}

/// Carcyclopedia menu environment (database, camera, scene, menu controls).
#[derive(Debug, Clone, Default)]
pub struct CarcEnv {
    pub car_db: CarDatabase,
    pub camera: CameraModeStack,
    pub scene: SceneStore,
    pub hidden: BTreeMap<u32, bool>,
    pub disabled: BTreeMap<u32, bool>,
    pub texts: BTreeMap<u32, String>,
    pub text_ids: BTreeMap<u32, u32>,
    pub dwords: BTreeMap<u32, u32>,
    pub range_floats: BTreeMap<u32, (f32, f32)>,
    pub components: BTreeMap<u32, MenuComponent>,
    pub mouse_events: Vec<(u32, i32, i32, i32, u32, u32)>,
    pub loaded_models: Vec<(FrameId, String)>,
    pub prepared_cars: Vec<FrameId>,
    pub roof_commands: Vec<(FrameId, bool)>,
    pub closed_code: Option<i32>,
}

/// Car encyclopedia menu (`GM_Carcyclopedia`, `ui/g_m_carc.h`).
#[derive(Debug, Clone, PartialEq)]
pub struct CarcyclopediaMenu {
    pub car: i32,
    pub color: u32,
    pub model: Option<FrameId>,
    pub turntable: Option<FrameId>,
    pub autosalon: Option<FrameId>,
    pub autosalon2: Option<FrameId>,
    pub angle: f32,
    pub unknown_50: f32,
    pub zoom: f32,
    pub speed: f32,
    pub show_mode: bool,
    pub cars: Vec<u32>,
    pub names: Vec<String>,
    pub roof_off: bool,
    pub cursor_x: i32,
    pub cursor_y: i32,
}

impl Default for CarcyclopediaMenu {
    fn default() -> Self {
        Self {
            car: 0,
            color: 0,
            model: None,
            turntable: None,
            autosalon: None,
            autosalon2: None,
            angle: 0.0,
            unknown_50: 60.0,
            zoom: 1.0,
            speed: CARC_SPEED,
            show_mode: false,
            cars: Vec::new(),
            names: Vec::new(),
            roof_off: false,
            cursor_x: 0,
            cursor_y: 0,
        }
    }
}

impl CarcyclopediaMenu {
    /// `GM_Carcyclopedia::OnClose` (`Game.exe` RVA `0x1d7ae0`, `g_m_carc.cpp:81`).
    pub fn on_close(&mut self, env: &mut CarcEnv) -> i32 {
        env.car_db.unload_details();
        if let Some(m) = self.model.take() {
            env.scene.release_frame(m);
        }
        env.camera.pop_mode(false);
        0
    }

    /// `GM_Carcyclopedia::OnKey` (`Game.exe` RVA `0x1d80c0`, `g_m_carc.cpp:147`).
    pub fn on_key(&mut self, key: u8, _shift_keys: u32, env: &mut CarcEnv) -> i32 {
        if !self.show_mode {
            match key {
                DIK_UP | DIK_NUMPAD8 => {
                    if self.car > 0 {
                        self.car -= 1;
                    } else {
                        self.car = 0;
                    }
                    self.refresh_car(env);
                }
                DIK_DOWN | DIK_NUMPAD2 => {
                    if !self.names.is_empty() {
                        if self.car < 0 {
                            self.car = 0;
                        } else if (self.car as usize) < self.names.len() - 1 {
                            self.car += 1;
                        }
                    }
                    self.refresh_car(env);
                }
                DIK_LEFT | DIK_NUMPAD4 => {
                    if self.color > 0 {
                        self.color -= 1;
                    } else if let Some(&car_desc) = self.cars.get(self.car.max(0) as usize) {
                        self.color = env.car_db.get_car_max_color(car_desc);
                    }
                    self.refresh_car(env);
                }
                DIK_RIGHT | DIK_NUMPAD6 => {
                    self.color = self.color.saturating_add(1);
                    self.refresh_car(env);
                }
                _ => {}
            }
        }
        match key {
            DIK_PRIOR | DIK_NUMPAD9 => {
                if self.car > 1 {
                    self.car -= 1;
                } else {
                    self.car = 0;
                }
                self.refresh_car(env);
                return 0;
            }
            DIK_NEXT | DIK_NUMPAD3 => {
                if !self.names.is_empty() {
                    let last = (self.names.len() - 1) as i32;
                    if self.car < last {
                        self.car += 1;
                    } else {
                        self.car = last;
                    }
                }
                self.refresh_car(env);
                return 0;
            }
            DIK_HOME | DIK_NUMPAD7 => {
                self.car = 0;
                self.refresh_car(env);
                return 0;
            }
            DIK_END | DIK_NUMPAD1 => {
                self.car = if self.names.is_empty() {
                    0
                } else {
                    (self.names.len() - 1) as i32
                };
                self.refresh_car(env);
                return 0;
            }
            DIK_C => {
                self.roof_off = !self.roof_off;
                if let Some(m) = self.model {
                    env.roof_commands.push((m, self.roof_off));
                }
                return 0;
            }
            DIK_RETURN | DIK_NUMPADENTER | DIK_H | DIK_SPACE => {
                self.show_mode = !self.show_mode;
                env.hidden.insert(CARC_WINDOW_LIST, !self.show_mode);
                env.hidden.insert(CARC_WINDOW_SHOW, self.show_mode);
                return 0;
            }
            DIK_ESCAPE => {
                env.closed_code = Some(-1);
            }
            _ => {}
        }
        0
    }

    /// `GM_Carcyclopedia::OnClick` (`Game.exe` RVA `0x1d8400`, `g_m_carc.cpp:230`).
    pub fn on_click(&mut self, id: u32, env: &CarcEnv) -> i32 {
        if id == CARC_VIEW {
            let (dx, dy) = env
                .range_floats
                .get(&CARC_VIEW)
                .copied()
                .unwrap_or((0.0, 0.0));
            if dx.is_finite() && dy.is_finite() {
                self.angle += dx;
                self.zoom += dy;
                self.speed = dx;
            }
        }
        0
    }

    /// `GM_Carcyclopedia::OnMouse` (`Game.exe` RVA `0x1d8450`, `g_m_carc.cpp:247`).
    pub fn on_mouse(
        &mut self,
        x: i32,
        y: i32,
        z: i32,
        buttons: u32,
        time: u32,
        env: &mut CarcEnv,
    ) -> i32 {
        let dx = x.saturating_sub(self.cursor_x);
        let dy = y.saturating_sub(self.cursor_y);
        let t = (time as f32) * 0.001;
        let over_view = (buttons & MENUMOUSE_LEFT) != 0
            && env
                .components
                .get(&CARC_VIEW)
                .map(|c| c.is_over_active(x as f32, y as f32))
                .unwrap_or(false);
        if over_view {
            self.angle += dx as f32;
            self.zoom -= (dy as f32) * 0.005;
            self.speed = if t > MRG_ZERO { (dx as f32) / t } else { 0.0 };
        } else {
            self.angle += t * self.speed;
            let k = (t * 2.0).min(1.0);
            self.speed = self.speed * (1.0 - k) + k * CARC_SPEED;
        }
        if z != 0 {
            let forward_to_list = env
                .components
                .get(&CARC_LIST)
                .map(|c| !c.is_over_active(x as f32, y as f32))
                .unwrap_or(false);
            if forward_to_list {
                env.mouse_events.push((CARC_LIST, x, y, z, buttons, time));
            }
        }
        0
    }

    /// `GM_Carcyclopedia::RefreshCar` (`Game.exe` RVA `0x1d8590`, `g_m_carc.cpp:278`).
    pub fn refresh_car(&mut self, env: &mut CarcEnv) {
        let id = if let Some(&car_desc) = self.cars.get(self.car.max(0) as usize) {
            if self.color > env.car_db.get_car_max_color(car_desc) {
                self.color = 0;
            }
            env.car_db.get_id_by_params(car_desc, 0, self.color)
        } else {
            1
        };

        env.disabled
            .insert(CARC_COLORS, env.car_db.get_car_max_color(id) != 0);
        env.texts
            .insert(CARC_NAME, env.car_db.get_car_name(id).to_string());
        env.text_ids.insert(
            CARC_SECOND_NAME,
            env.car_db.get_car_second_name(id, self.color),
        );
        if let Some(desc_id) = env.car_db.get_car_details_text_id(id) {
            env.text_ids.insert(CARC_DESCRIPTION, desc_id);
        }

        let model_name = env.car_db.get_car_model(id, false);
        if let Some(old_model) = self.model.take() {
            env.scene.release_frame(old_model);
        }
        let new_model = env.scene.create_frame("CarcCar", FRAME_MODEL, 0);
        let parent = self.turntable.or(env.scene.primary_sector);
        env.scene.link_frame(new_model, parent);
        env.loaded_models.push((new_model, model_name));
        env.scene
            .set_frame_pos(new_model, Vec3::new(0.0, -0.01, 0.0));
        env.scene.set_frame_dir1(
            new_model,
            Vec3::new(1.0, 0.0, 0.0),
            Vec3::new(0.0, 1.0, 0.0),
        );
        env.scene.update_frame(new_model);
        if let Some(f) = env.scene.frames.get_mut(new_model) {
            f.name = "CarcCar".to_string();
        }
        env.prepared_cars.push(new_model);
        env.roof_commands.push((new_model, self.roof_off));
        self.model = Some(new_model);
        env.dwords.insert(CARC_LIST, self.car.max(0) as u32);
    }
}

// ===========================================================================
// GROUP 10: Menu Component Factory (game/ui/g_m_comps.h - 1 function)
// ===========================================================================

/// Menu item design descriptor (`GM_DesignStruct`, `ui/g_menu.h`).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct MenuDesignStruct {
    pub id: u32,
    pub comp_type: u32,
    pub x: f32,
    pub y: f32,
    pub sx: f32,
    pub sy: f32,
    pub text_id: u32,
    pub flags: u32,
}

/// Base menu component (`GM_Component`, `ui/g_m_comps.h`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct MenuComponent {
    pub id: u32,
    pub flags: u32,
    pub text_id: u32,
    pub text: Option<String>,
    pub x: f32,
    pub y: f32,
    pub sx: f32,
    pub sy: f32,
    pub rel_x: f32,
    pub rel_y: f32,
    pub parent: Option<usize>,
    pub children: Vec<usize>,
}

impl MenuComponent {
    /// `GM_Component::IsOverActive` (`g_m_comps.h:94`).
    pub fn is_over_active(&self, px: f32, py: f32) -> bool {
        if !px.is_finite()
            || !py.is_finite()
            || !self.x.is_finite()
            || !self.y.is_finite()
            || !self.sx.is_finite()
            || !self.sy.is_finite()
        {
            return false;
        }
        let lx = px - self.x;
        let ly = py - self.y;
        lx >= 0.0 && lx <= self.sx && ly >= 0.0 && ly <= self.sy
    }
}

/// Component arena & text database backing `G_Factory<GM_Component>::Make`.
#[derive(Debug, Clone)]
pub struct MenuComponentArena {
    pub screen_scale_x: f32,
    pub screen_scale_y: f32,
    pub text_db: BTreeMap<u32, String>,
    pub components: Vec<MenuComponent>,
}

impl Default for MenuComponentArena {
    fn default() -> Self {
        Self {
            screen_scale_x: 1.0,
            screen_scale_y: 1.0,
            text_db: BTreeMap::new(),
            components: Vec::new(),
        }
    }
}

/// Factory for `GM_Component` (`G_Factory<GM_Component>`, `ui/g_m_comps.h`).
pub struct ComponentFactory;

impl ComponentFactory {
    /// `G_Factory<GM_Component>::Make` (`Game.exe` RVA `0x1d90f0`,
    /// `ui/g_m_comps.h:2381`, `ui/g_menu.h:155`, `ui/g_menu.cpp:606`).
    ///
    /// Allocates and initializes a `MenuComponent` scaled by `screen_scale`,
    /// resolves `text_id` when non-zero, and attaches it to `parent` if given.
    pub fn make(
        design: &MenuDesignStruct,
        parent: Option<usize>,
        arena: &mut MenuComponentArena,
    ) -> Option<usize> {
        if !design.x.is_finite()
            || !design.y.is_finite()
            || !design.sx.is_finite()
            || !design.sy.is_finite()
            || !arena.screen_scale_x.is_finite()
            || !arena.screen_scale_y.is_finite()
        {
            return None;
        }
        if let Some(pid) = parent {
            let p = arena.components.get(pid)?;
            if p.children.len() >= MAX_MENU_CHILDREN {
                return None;
            }
        }
        let rel_x = design.x * arena.screen_scale_x;
        let rel_y = design.y * arena.screen_scale_y;
        let sx = design.sx * arena.screen_scale_x;
        let sy = design.sy * arena.screen_scale_y;
        let text = if design.text_id != 0 {
            arena.text_db.get(&design.text_id).cloned()
        } else {
            None
        };
        let comp_id = arena.components.len();
        arena.components.push(MenuComponent {
            id: design.id,
            flags: design.flags,
            text_id: design.text_id,
            text,
            x: rel_x,
            y: rel_y,
            sx,
            sy,
            rel_x,
            rel_y,
            parent,
            children: Vec::new(),
        });
        if let Some(pid) = parent {
            arena.components[pid].children.push(comp_id);
        }
        Some(comp_id)
    }
}

/// Keep `PI` referenced for completeness with angle conversions.
pub const DEG_TO_RAD: f32 = PI / 180.0;

// ---------------------------------------------------------------------------
// Unit Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rail_human_do_panic_standing_and_sitting() {
        let mut scene = SceneStore::new();
        let model = scene.create_frame("pass", FRAME_MODEL, 0);
        let mut rng = MsvcRng::new(42);

        let mut h = RailHuman {
            state: RH_TO_SEAT,
            frame_model: Some(model),
            anim_container: Some(RailAnimMachine::default()),
            animation_number: RANIM_WALK,
            ..RailHuman::default()
        };
        h.do_panic(5000, &mut rng, &mut scene);
        assert_eq!(h.state, RH_PANIC);
        assert_eq!(h.old_state, RH_TO_SEAT);
        assert_eq!(h.old_animation_number, RANIM_WALK);
        assert_eq!(h.fear.period, 5000);
        assert_eq!(h.fear.time, 0);
        assert!((RANIM_PANIKA_STOJ..RANIM_PANIKA_STOJ + 6).contains(&h.animation_number));
        assert_eq!(scene.frames[model].tick_total, 1);

        let mut sitting = RailHuman {
            state: RH_SITTING,
            frame_model: Some(model),
            anim_container: Some(RailAnimMachine::default()),
            animation_number: RANIM_SED,
            ..RailHuman::default()
        };
        sitting.do_panic(3000, &mut rng, &mut scene);
        assert_eq!(sitting.state, RH_SCARED_SITTING);
        assert_eq!(sitting.fear.period, 3000);
        assert!((RANIM_SED_PANIKA..RANIM_SED_PANIKA + 2).contains(&sitting.animation_number));

        // Dead passenger does not panic.
        let mut dead = RailHuman {
            state: RH_DEAD,
            ..RailHuman::default()
        };
        dead.do_panic(1000, &mut rng, &mut scene);
        assert_eq!(dead.state, RH_DEAD);
    }

    #[test]
    fn rail_human_is_woman_property_check() {
        let mut scene = SceneStore::new();
        let root = scene.create_frame("woman_model", FRAME_MODEL, 0);
        let back = scene.create_frame("back1", FRAME_NULL, 0);
        scene.frames[back].property = "b001".to_string();
        scene.link_frame(back, Some(root));

        let h = RailHuman {
            frame_model: Some(root),
            ..RailHuman::default()
        };
        assert!(h.is_woman(&scene));

        // Too short (<= 3 chars) -> false
        scene.frames[back].property = "B01".to_string();
        assert!(!h.is_woman(&scene));

        // Male code ('A'...) -> false
        scene.frames[back].property = "A001".to_string();
        assert!(!h.is_woman(&scene));
    }

    #[test]
    fn rail_entries_add_and_destroy() {
        let mut entries = RailEntries::default();
        assert!(entries.add_entry(&RailEntry {
            inner_pos: Vec3::new(1.0, 0.0, 2.0),
            outer_pos: Vec3::new(3.0, 0.0, 2.0),
        }));
        assert!(!entries.add_entry(&RailEntry {
            inner_pos: Vec3::new(f32::NAN, 0.0, 0.0),
            outer_pos: Vec3::ZERO,
        }));
        assert_eq!(entries.num_entries(), 1);
        entries.destroy();
        assert_eq!(entries.num_entries(), 0);
    }

    #[test]
    fn rail_doors_lifecycle_open_tick_place_close_destroy() {
        let mut scene = SceneStore::new();
        let right = scene.create_frame("RAIL_DOOR_0_R", FRAME_NULL, 0);
        let left = scene.create_frame("RAIL_DOOR_0_L", FRAME_NULL, 0);

        let mut doors = RailDoors::default();
        doors.init();
        assert_eq!(doors.state, RDOORS_CLOSED);
        assert_eq!(doors.max_angle, FRAC_PI_2);
        assert!(doors.add_frame(right, true));
        assert!(doors.add_frame(left, false));

        doors.open();
        assert_eq!(doors.state, RDOORS_OPENING);
        doors.tick(500);
        assert!((doors.angle - 0.5).abs() < 1e-5);
        doors.place(&mut scene);
        assert_eq!(scene.frames[right].rot, doors.rot_right);
        assert_eq!(scene.frames[left].rot, doors.rot_left);
        assert!((doors.rot_right.v.y + doors.rot_left.v.y).abs() < 1e-5);

        doors.tick(2000);
        assert_eq!(doors.state, RDOORS_OPEN);
        assert!((doors.angle - FRAC_PI_2).abs() < 1e-5);

        doors.close();
        assert_eq!(doors.state, RDOORS_CLOSING);
        doors.tick(2000);
        assert_eq!(doors.state, RDOORS_CLOSED);
        assert_eq!(doors.angle, 0.0);

        doors.destroy();
        assert!(doors.leaves_left.is_empty());
        assert!(doors.leaves_right.is_empty());
    }

    fn make_quad_glass_frame(scene: &mut SceneStore, pos: Vec3) -> (FrameId, MaterialId) {
        let mat = scene.create_material();
        scene.materials[mat].diffuse = Vec3::new(0.8, 0.9, 1.0);
        let mut level = MeshLevel {
            vertices: vec![
                Vertex {
                    pos: Vec3::new(0.0, 0.0, 0.0),
                    normal: Vec3::new(0.0, 0.0, 1.0),
                    tex: Vec2::new(0.0, 0.0),
                },
                Vertex {
                    pos: Vec3::new(0.4, 0.0, 0.0),
                    normal: Vec3::new(0.0, 0.0, 1.0),
                    tex: Vec2::new(1.0, 0.0),
                },
                Vertex {
                    pos: Vec3::new(0.4, 0.4, 0.0),
                    normal: Vec3::new(0.0, 0.0, 1.0),
                    tex: Vec2::new(1.0, 1.0),
                },
            ],
            fgroups: vec![FaceGroup {
                material: Some(mat),
                faces: vec![TriFace::new(0, 1, 2)],
            }],
            mesh_flags: MESHF_ENVMAP,
            bbox: BBox::default(),
            ref_count: 1,
        };
        level.update_bbox();
        let mesh = scene.create_mesh();
        scene.meshes[mesh].lods.push(level);
        let frm = scene.create_visual_object("GLASS_0");
        scene.frames[frm].mesh = Some(mesh);
        scene.set_frame_pos(frm, pos);
        (frm, mat)
    }

    #[test]
    fn rail_glass_and_window_hit_and_restore() {
        let mut scene = SceneStore::new();
        scene.ground_plane_y = Some(0.0);
        let (frm, orig_mat) = make_quad_glass_frame(&mut scene, Vec3::new(0.0, 2.0, 0.0));
        let mut glass_sys = BreakPlainGlass::default();
        assert!(glass_sys.init(4));
        let mut rng = MsvcRng::new(7);

        let mut rg = RailGlass::default();
        assert!(rg.add_window(&RailWindow {
            state: RWINDOW_WHOLE,
            frame: Some(frm),
            wagon_num: 0,
            cracked_mesh: None,
            own_mesh: None,
        }));
        rg.game_init(&mut scene);
        assert_eq!(rg.orig_material, Some(orig_mat));
        assert!(rg.glass_material.is_some());
        let gm = rg.glass_material;

        // First hit cracks the window.
        rg.windows[0].hit(
            Vec3::new(1.0, 0.0, 0.0),
            gm,
            &mut glass_sys,
            &mut scene,
            &mut rng,
        );
        assert_eq!(rg.windows[0].state, RWINDOW_CRACKED);
        assert!(!scene.frames[frm].on);
        assert!(rg.windows[0].cracked_mesh.is_some());

        // Second hit breaks the window and plays lustr1.wav.
        rg.windows[0].hit(
            Vec3::new(1.0, 0.0, 0.0),
            gm,
            &mut glass_sys,
            &mut scene,
            &mut rng,
        );
        assert_eq!(rg.windows[0].state, RWINDOW_BROKEN);
        assert_eq!(glass_sys.dices.len(), 1);
        assert_eq!(
            scene.played_sounds.last().map(|s| s.file.as_str()),
            Some("lustr1.wav")
        );

        // GameDone restores original mesh & turns frame back on.
        rg.game_done(&mut scene);
        assert!(rg.windows.is_empty());
        assert!(scene.frames[frm].on);
        assert!(glass_sys.done(&mut scene));
    }

    #[test]
    fn turnout_defaults_load_coll_and_nodes_ok() {
        let mut t = Turnout::new();
        assert_eq!(t.actor_type, ACTOR_TURNOUT);
        assert!(!t.switched);
        assert!((t.max_angle - 0.5).abs() < 1e-6);
        assert!((t.turn_speed - 0.004).abs() < 1e-6);
        assert_eq!(t.sound_id, 0x85);
        assert_eq!(t.node_id, 0x7b);
        assert_eq!(t.rail1_node_id, 0x7c);
        assert_eq!(t.rail2_node_id, 0x7d);
        assert_eq!(fixed_cstr_to_str(&t.rail1_name), "rail1");
        assert_eq!(fixed_cstr_to_str(&t.rail2_name), "rail2");

        // Build valid 86-byte chunk payload (version + switched + 2 f32 + i32 + 3 u32 + 2x32B).
        let mut buf = Vec::with_capacity(90);
        buf.push(0u8);
        buf.push(1u8);
        buf.extend_from_slice(&0.75f32.to_le_bytes());
        buf.extend_from_slice(&0.01f32.to_le_bytes());
        buf.extend_from_slice(&0x90i32.to_le_bytes());
        buf.extend_from_slice(&10u32.to_le_bytes());
        buf.extend_from_slice(&20u32.to_le_bytes());
        buf.extend_from_slice(&30u32.to_le_bytes());
        buf.extend_from_slice(&write_fixed_cstr_32("trackA"));
        buf.extend_from_slice(&write_fixed_cstr_32("trackB"));
        assert!(t.load_data(&buf));
        assert!(t.switched);
        assert!((t.max_angle - 0.75).abs() < 1e-6);
        assert_eq!(fixed_cstr_to_str(&t.rail1_name), "trackA");
        assert_eq!(fixed_cstr_to_str(&t.rail2_name), "trackB");

        // Truncated buffer rejected without corrupting state.
        assert!(!t.load_data(&buf[..20]));

        // SetCollPos puts sphere 0.8 above pos along Y axis.
        t.pos = Vec3::new(1.0, 2.0, 3.0);
        t.rot_matrix = Mat4::IDENTITY;
        t.set_coll_pos();
        assert!((t.coll.pos.y - 2.8).abs() < 1e-5);

        // NodesOK check.
        let web = WebPathTable {
            node_ids: vec![5, 10, 20, 30],
        };
        let (mut n, mut r1, mut r2) = (0, 0, 0);
        assert!(t.nodes_ok(&web, &mut n, &mut r1, &mut r2));
        assert_eq!((n, r1, r2), (1, 2, 3));

        t.rail2_node_id = 20; // duplicate node id -> false
        assert!(!t.nodes_ok(&web, &mut n, &mut r1, &mut r2));
    }

    #[test]
    fn wagon_cb_enum_frame_matches_kolo_prefix_in_reverse_child_order() {
        let mut scene = SceneStore::new();
        let root = scene.create_frame("wagon01", FRAME_MODEL, 0);
        let c0 = scene.create_frame("body.kolo_fl", FRAME_NULL, 0);
        let c1 = scene.create_frame("KOLO_fr", FRAME_NULL, 0);
        let c2 = scene.create_frame("door_left", FRAME_NULL, 0);
        let c3 = scene.create_frame("bogie.kolo_rr", FRAME_NULL, 0);
        scene.link_frame(c0, Some(root));
        scene.link_frame(c1, Some(root));
        scene.link_frame(c2, Some(root));
        scene.link_frame(c3, Some(c2));

        let mut wheels = Vec::new();
        wagon_cb_enum_frame(&scene, root, &mut wheels);
        // Reverse traversal visits c2 -> c3, then c1, then c0.
        assert_eq!(wheels, vec![c3, c1, c0]);
    }

    #[test]
    fn break_plain_glass_tick_settles_and_pools_and_dice_assign() {
        let mut scene = SceneStore::new();
        scene.ground_plane_y = Some(0.0);
        let (frm, _) = make_quad_glass_frame(&mut scene, Vec3::new(0.0, 1.0, 0.0));
        let mut glass = BreakPlainGlass::default();
        assert!(!glass.init(-1));
        assert!(glass.init(2));

        let mut rng = MsvcRng::new(123);
        glass.break_glass(
            frm,
            Some(Vec3::new(0.5, 0.0, 0.0)),
            "glass.wav",
            true,
            &mut scene,
            &mut rng,
        );
        assert_eq!(glass.dices.len(), 1);
        assert!(glass.dices[0].num_objs >= 1);

        // Test S_DICE::operator=
        let mut copy = GlassDice::default();
        copy.assign_from(&glass.dices[0]);
        assert_eq!(copy.num_objs, glass.dices[0].num_objs);

        // Tick until shards settle and move to pool.
        for _ in 0..80 {
            glass.tick(50, &mut scene, &mut rng);
        }
        assert!(glass.dices.is_empty());
        assert!(!glass.pool[0].frames.is_empty());

        assert!(glass.done(&mut scene));
        glass.destroy();
        assert!(glass.pool.is_empty());
    }

    #[test]
    fn debris_generate_flash_and_prepare_object() {
        let mut scene = SceneStore::new();
        let mut debris = DebrisSystem::default();
        let mut rng = MsvcRng::new(99);
        let init = FlashInit {
            count: 5,
            pos: Vec3::new(1.0, 2.0, 3.0),
            drift: Some(Vec3::new(0.1, 0.0, 0.0)),
            dir: Vec3::new(0.0, 1.0, 0.0),
            dir_spread: 0.25,
            pos_spread: 0.1,
            speed_min: 4.0,
            speed_max: 8.0,
            time_min: 0.2,
            time_max: 0.6,
        };
        debris.generate_flash(&init, &mut rng);
        assert_eq!(debris.flashes.len(), 5);
        for f in &debris.flashes {
            assert_eq!(f.tail, init.pos);
            assert_eq!(f.head_speed, f.tail_speed);
            assert!(f.life_time >= 0.2 && f.life_time <= 0.61);
        }

        let obj = scene.create_visual_object("debris_0");
        assert!(debris.prepare_object(obj, 0.5, Some(Vec3::new(0.4, 0.3, 0.2)), &mut scene));
        let mesh_id = scene.frames[obj].mesh.expect("mesh attached");
        assert_eq!(scene.meshes[mesh_id].lods[0].vertices.len(), 6);
        assert_eq!(scene.meshes[mesh_id].lods[0].fgroups[0].faces.len(), 2);

        // Default grey when color is None.
        let obj2 = scene.create_visual_object("debris_1");
        assert!(debris.prepare_object(obj2, 1.0, None, &mut scene));
        let mid2 = scene.frames[obj2].mesh.unwrap();
        let mat2 = scene.meshes[mid2].lods[0].fgroups[0].material.unwrap();
        assert_eq!(scene.materials[mat2].diffuse, Vec3::new(0.1, 0.1, 0.1));
    }

    #[test]
    fn debris_generate_debris_and_flash_vc6_parity() {
        let mut scene = SceneStore::new();
        scene.active_camera_dir = Vec3::new(0.0, 0.0, -1.0);
        let mut debris = DebrisSystem::default();
        let mut rng = MsvcRng::new(42);
        let mut ref_rng = MsvcRng::new(42);

        let pos = Vec3::new(10.0, 2.5, -4.0);
        let size = 0.6_f32;
        let speed = 3.0_f32;
        let time = 5.0_f32;
        let color = Some(Vec3::new(0.5, 0.4, 0.3));
        debris.generate_debris(pos, 2, size, speed, time, color, &mut scene, &mut rng);
        assert_eq!(debris.debris.len(), 2);

        // Verify exact VC6 RNG consumption, roll_speed (11.309733f + alternating +/-0.7f),
        // velocity divisor (32766.0f), SetFrameSectorPos, debustize, and -camera_dir.
        for (idx, piece) in debris.debris.iter().enumerate() {
            assert!(piece.alive);
            assert_eq!(piece.roll, 0.0);
            let fid = piece.frame.expect("debris frame created");
            let frame = &scene.frames[fid];
            assert!(frame.debustized);
            assert!(frame.on);
            assert!(frame.sector_assigned);
            assert_eq!(frame.sector_pos, Some(pos));
            assert_eq!(frame.pos, pos);
            assert_eq!(frame.dir, Vec3::new(0.0, 0.0, 1.0)); // -active_camera_dir
            assert!(frame.update_count >= 1);

            let expected_size = (ref_rng.next_rand() as f32 * (0.3 / 32767.0) + 0.7) * size;
            let mid = frame.mesh.expect("debris mesh attached");
            assert!((scene.meshes[mid].lods[0].vertices[0].pos.y - expected_size).abs() < 1e-5);
            let expected_roll_speed = if idx == 0 {
                11.309733_f32 * (ref_rng.next_rand() as f32 / 32767.0 + 0.7)
            } else {
                -11.309733_f32 * (ref_rng.next_rand() as f32 / 32767.0 - 0.7)
            };
            assert!((piece.roll_speed - expected_roll_speed).abs() < 1e-5);

            let vx = (ref_rng.next_rand() as f32 * (2.0 / 32766.0) - 1.0) * speed;
            let vz = (ref_rng.next_rand() as f32 * (2.0 / 32766.0) - 1.0) * speed;
            let mut expected_vel = Vec3::new(vx, 1.0, vz);
            expected_vel.normalize();
            let rand_unit = ref_rng.next_rand() as f32 / 32767.0;
            expected_vel = expected_vel.scale((rand_unit * 0.3 + 0.7) * time);
            assert!((piece.velocity.x - expected_vel.x).abs() < 1e-5);
            assert!((piece.velocity.y - expected_vel.y).abs() < 1e-5);
            assert!((piece.velocity.z - expected_vel.z).abs() < 1e-5);
        }

        // Early return on null visual frame creation: spawns nothing and consumes no RNG.
        let mut fail_scene = SceneStore::new();
        fail_scene.fail_visual_create = true;
        let mut fail_debris = DebrisSystem::default();
        let mut rng_null = MsvcRng::new(7);
        fail_debris.generate_debris(pos, 5, size, speed, time, None, &mut fail_scene, &mut rng_null);
        assert!(fail_debris.debris.is_empty());
        assert_eq!(rng_null, MsvcRng::new(7));

        // Early return on PrepareObject failure: stops at first piece without pushing.
        let mut prep_fail_scene = SceneStore::new();
        prep_fail_scene.fail_debris_prepare = true;
        let mut prep_fail_debris = DebrisSystem::default();
        let frames_before = prep_fail_scene.frames.len();
        prep_fail_debris.generate_debris(
            pos,
            4,
            size,
            speed,
            time,
            None,
            &mut prep_fail_scene,
            &mut rng_null,
        );
        assert!(prep_fail_debris.debris.is_empty());
        assert_eq!(prep_fail_scene.frames.len(), frames_before + 1);

        // GenerateFlash VC6 parity:
        // - |dir.*| < 0.001 zeroed, zero dir normalizes to (0,1,0) via LS3DF Normalize
        // - integer division `(rand() % 100 / 100) == 0` forces speed == speed_min
        // - None drift produces Vec3::ZERO
        let mut flash_sys = DebrisSystem::default();
        let mut rng_f = MsvcRng::new(17);
        flash_sys.generate_flash(
            &FlashInit {
                count: 2,
                pos: Vec3::new(1.0, 2.0, 3.0),
                drift: None,
                dir: Vec3::new(0.0005, -0.0002, 0.0001), // all < 0.001 -> zeroed
                dir_spread: 0.5,
                pos_spread: 0.5,
                speed_min: 6.5,
                speed_max: 25.0,
                time_min: 0.1,
                time_max: 0.5,
            },
            &mut rng_f,
        );
        assert_eq!(flash_sys.flashes.len(), 2);
        for f in &flash_sys.flashes {
            assert_eq!(f.head, Vec3::new(1.0, 2.0, 3.0));
            assert_eq!(f.tail, Vec3::new(1.0, 2.0, 3.0));
            assert_eq!(f.drift, Vec3::ZERO);
            // Zero dir -> LS3DF Normalize produces (0, 1, 0), scaled by speed_min = 6.5.
            assert_eq!(f.head_speed, Vec3::new(0.0, 6.5, 0.0));
            assert_eq!(f.tail_speed, Vec3::new(0.0, 6.5, 0.0));
        }
    }

    #[test]
    fn racing_osegment_defaults() {
        let seg = RacingOSegment::new();
        assert_eq!(seg.count, 0);
        assert_eq!(seg.time, u32::MAX);
    }

    #[test]
    fn console_lifecycle_tick_and_render() {
        let mut con = Console::new();
        assert_eq!((con.r, con.g, con.b), (255, 255, 255));
        assert_eq!(con.lines, 100);
        assert_eq!(con.time, 1000);

        con.text_lines.push(ConsoleLine::new("AB"));
        con.text_lines.push(ConsoleLine::new("C D"));

        let mut ctx = ConsoleRenderCtx::new(800, 600);
        for ch in *b"ABCD" {
            ctx.font_table[ch as usize] = FontChar {
                left: 0.0,
                top: 0.0,
                right: 0.1,
                bottom: 0.1,
                width: 0.5,
            };
        }
        con.render(&mut ctx);
        assert_eq!(ctx.draw_batches.len(), 1);
        // 4 visible glyphs ('A','B','C','D') * 6 verts each = 24 verts; space has width 0.
        assert_eq!(ctx.draw_batches[0].len(), 24);

        // Tick past 1000 ms pops the first line.
        con.tick(1000);
        assert_eq!(con.text_lines.len(), 1);
        assert_eq!(con.text_lines[0].text, "C D");

        con.destroy();
        assert!(con.text_lines.is_empty());
        assert_eq!(con.elapsed, 0);
    }

    #[test]
    fn enabled_cars_have_car_by_level_and_global() {
        let mut ec = EnabledCars::default();
        ec.cars[1] = 1 << 5; // index 37
        ec.level_cars[2][0] = 1 << 3; // level 2, index 3

        assert!(ec.have_car(37, false));
        assert!(!ec.have_car(38, false));
        assert!(ec.have_car((2 << CAR_LEVEL_SHIFT) | 3, true));
        assert!(!ec.have_car((1 << CAR_LEVEL_SHIFT) | 3, true));
        assert!(!ec.have_car((5 << CAR_LEVEL_SHIFT) | 3, true));
        assert!(!ec.have_car(500, false)); // out of 128-bit table -> safe false
    }

    #[test]
    fn carcyclopedia_keys_click_mouse_refresh_and_close() {
        let mut env = CarcEnv {
            scene: SceneStore::new(),
            ..CarcEnv::default()
        };
        env.car_db.details_loaded = true;
        env.car_db.entries.insert(
            1,
            CarDbEntry {
                id: 1,
                name: "Bolt Ace".to_string(),
                model_base: "fordt".to_string(),
                max_color: 2,
                second_name_ids: vec![101, 102, 103],
                description_text_id: Some(501),
            },
        );
        env.car_db.entries.insert(
            2,
            CarDbEntry {
                id: 2,
                name: "Lassiter V16".to_string(),
                model_base: "cadil".to_string(),
                max_color: 0,
                second_name_ids: vec![201],
                description_text_id: Some(502),
            },
        );
        env.range_floats.insert(CARC_VIEW, (15.0, -0.25));
        env.components.insert(
            CARC_VIEW,
            MenuComponent {
                x: 0.0,
                y: 0.0,
                sx: 400.0,
                sy: 400.0,
                ..MenuComponent::default()
            },
        );
        env.components.insert(
            CARC_LIST,
            MenuComponent {
                x: 500.0,
                y: 0.0,
                sx: 200.0,
                sy: 400.0,
                ..MenuComponent::default()
            },
        );

        let mut menu = CarcyclopediaMenu {
            cars: vec![1, 2],
            names: vec!["Bolt Ace".to_string(), "Lassiter V16".to_string()],
            ..CarcyclopediaMenu::default()
        };
        menu.refresh_car(&mut env);
        assert_eq!(
            env.texts.get(&CARC_NAME).map(String::as_str),
            Some("Bolt Ace")
        );
        assert_eq!(env.disabled.get(&CARC_COLORS), Some(&true));
        assert_eq!(env.text_ids.get(&CARC_DESCRIPTION), Some(&501));

        // Navigate down to car 1 ("Lassiter V16").
        menu.on_key(DIK_DOWN, 0, &mut env);
        assert_eq!(menu.car, 1);
        assert_eq!(
            env.texts.get(&CARC_NAME).map(String::as_str),
            Some("Lassiter V16")
        );

        // Toggle roof and show mode.
        menu.on_key(DIK_C, 0, &mut env);
        assert!(menu.roof_off);
        menu.on_key(DIK_SPACE, 0, &mut env);
        assert!(menu.show_mode);
        assert_eq!(env.hidden.get(&CARC_WINDOW_LIST), Some(&false));
        assert_eq!(env.hidden.get(&CARC_WINDOW_SHOW), Some(&true));

        // Click on view scroll applies range floats.
        menu.on_click(CARC_VIEW, &env);
        assert!((menu.angle - 15.0).abs() < 1e-5);
        assert!((menu.zoom - 0.75).abs() < 1e-5);

        // Mouse drag over view & wheel forwarded to list.
        menu.on_mouse(100, 100, 120, MENUMOUSE_LEFT, 50, &mut env);
        assert_eq!(env.mouse_events.len(), 1);
        assert_eq!(env.mouse_events[0].0, CARC_LIST);

        // Escape closes menu; OnClose unloads details and pops camera mode.
        menu.on_key(DIK_ESCAPE, 0, &mut env);
        assert_eq!(env.closed_code, Some(-1));
        assert_eq!(menu.on_close(&mut env), 0);
        assert!(!env.car_db.details_loaded);
        assert_eq!(env.camera.pop_calls, vec![false]);
    }

    #[test]
    fn component_factory_make_scales_and_links_parent() {
        let mut arena = MenuComponentArena {
            screen_scale_x: 1.5,
            screen_scale_y: 2.0,
            text_db: BTreeMap::from([(77, "Play".to_string())]),
            components: Vec::new(),
        };
        let root_design = MenuDesignStruct {
            id: 1,
            comp_type: 0x636f_6d70,
            x: 10.0,
            y: 20.0,
            sx: 100.0,
            sy: 50.0,
            text_id: 0,
            flags: 0x30,
        };
        let root = ComponentFactory::make(&root_design, None, &mut arena).unwrap();
        assert_eq!(arena.components[root].x, 15.0);
        assert_eq!(arena.components[root].y, 40.0);
        assert_eq!(arena.components[root].text, None);

        let child_design = MenuDesignStruct {
            id: 2,
            comp_type: 0x636f_6d70,
            x: 4.0,
            y: 5.0,
            sx: 20.0,
            sy: 10.0,
            text_id: 77,
            flags: 0x10,
        };
        let child = ComponentFactory::make(&child_design, Some(root), &mut arena).unwrap();
        assert_eq!(arena.components[child].parent, Some(root));
        assert_eq!(arena.components[child].text.as_deref(), Some("Play"));
        assert_eq!(arena.components[root].children, vec![child]);

        // Non-finite scale rejected safely.
        arena.screen_scale_x = f32::NAN;
        assert!(ComponentFactory::make(&child_design, Some(root), &mut arena).is_none());
    }

    #[test]
    fn console_right_aligned_reversed_upwards_and_custom_pos() {
        let mut con = Console::new();
        con.upwards = true;
        con.right_aligned = true;
        con.reversed = true;
        con.x = 0.9;
        con.y = 0.8;
        con.text_lines.push(ConsoleLine::new("HI"));
        let mut custom = ConsoleLine::new("X");
        custom.x = 0.5;
        custom.y = 0.5;
        custom.r = 10;
        custom.g = 20;
        custom.b = 30;
        con.text_lines.push(custom);

        let mut ctx = ConsoleRenderCtx::new(800, 600);
        for ch in *b"HIX" {
            ctx.font_table[ch as usize] = FontChar {
                left: 0.0,
                top: 0.0,
                right: 0.2,
                bottom: 0.2,
                width: 0.5,
            };
        }
        con.render(&mut ctx);
        assert_eq!(ctx.draw_batches.len(), 1);
        assert_eq!(ctx.draw_batches[0].len(), 18); // 3 glyphs * 6 verts
                                                   // First rendered line (reversed) is custom colored (10,20,30).
        assert_eq!(ctx.draw_batches[0][0].color, 0xff0a_141e);
    }

    #[test]
    fn turnout_rejects_non_finite_chunk_and_carc_key_edges() {
        let mut t = Turnout::new();
        let mut buf = vec![0u8; TURNOUT_CHUNK_SIZE];
        buf[2..6].copy_from_slice(&f32::NAN.to_le_bytes());
        assert!(!t.load_data(&buf));
        assert!((t.max_angle - 0.5).abs() < 1e-6);

        let mut env = CarcEnv {
            scene: SceneStore::new(),
            ..CarcEnv::default()
        };
        env.car_db.entries.insert(
            1,
            CarDbEntry {
                id: 1,
                name: "Car A".to_string(),
                model_base: "cara".to_string(),
                max_color: 2,
                second_name_ids: vec![1, 2, 3],
                description_text_id: None,
            },
        );
        let mut menu = CarcyclopediaMenu {
            cars: vec![1, 1, 1],
            names: vec!["A".to_string(), "B".to_string(), "C".to_string()],
            ..CarcyclopediaMenu::default()
        };
        menu.on_key(DIK_END, 0, &mut env);
        assert_eq!(menu.car, 2);
        menu.on_key(DIK_PRIOR, 0, &mut env);
        assert_eq!(menu.car, 1);
        menu.on_key(DIK_HOME, 0, &mut env);
        assert_eq!(menu.car, 0);
        menu.on_key(DIK_LEFT, 0, &mut env); // wraps to max_color = 2
        assert_eq!(menu.color, 2);
        menu.on_key(DIK_RIGHT, 0, &mut env); // exceeds max_color -> refresh resets to 0
        assert_eq!(menu.color, 0);
    }

    #[test]
    fn regression_m19_r1_glass_scene_console_debris_menu_fixes() {
        // #23: SceneStore::default() initializes like SceneStore::new().
        let def_scene = SceneStore::default();
        assert_eq!(def_scene.primary_sector, Some(0));
        assert_eq!(def_scene.frames.len(), 1);
        assert_eq!(def_scene.frames[0].name, "PrimarySector");
        assert_eq!(def_scene.ground_plane_normal, Vec3::new(0.0, 1.0, 0.0));

        // #38: SceneStore texture refcount handling in set_material_texture / duplicate_material.
        let mut scene = SceneStore::default();
        let t0 = scene.create_texture("t0", "", 0).unwrap();
        let t1 = scene.create_texture("t1", "", 0).unwrap();
        let m0 = scene.create_material();
        let m1 = scene.create_material();
        assert_eq!(scene.textures[t0].ref_count, 1);
        assert_eq!(scene.textures[t1].ref_count, 1);
        // Out-of-bounds material must not leak texture refcount.
        scene.set_material_texture(999, t0);
        assert_eq!(scene.textures[t0].ref_count, 1);
        // Replacing material texture decrements previous texture refcount.
        scene.set_material_texture(m0, t0);
        assert_eq!(scene.textures[t0].ref_count, 2);
        scene.set_material_texture(m0, t1);
        assert_eq!(scene.textures[t0].ref_count, 1);
        assert_eq!(scene.textures[t1].ref_count, 2);
        // duplicate_material decrements dst's old texture and preserves self-duplication refcount.
        scene.set_material_texture(m1, t0);
        assert_eq!(scene.textures[t0].ref_count, 2);
        assert!(scene.duplicate_material(m1, m0));
        assert_eq!(scene.textures[t0].ref_count, 1);
        assert_eq!(scene.textures[t1].ref_count, 3);
        assert!(scene.duplicate_material(m1, m1));
        assert_eq!(scene.textures[t1].ref_count, 3);

        // #4: prepare_glass_single_object skips empty shards without creating merged_id,
        // and only emits faces for shards with >= 3 vertices.
        let mut scene4 = SceneStore::default();
        let empty_shard = scene4.create_visual_object("empty");
        scene4.link_frame(empty_shard, scene4.primary_sector);
        let frames_before = scene4.frames.len();
        let mut empty_dice = GlassDice {
            frames: Vec::new(),
            objs: vec![GlassDiceObj {
                frame: Some(empty_shard),
                ..GlassDiceObj::default()
            }],
            num_objs: 1,
        };
        assert!(prepare_glass_single_object(&mut empty_dice, &mut scene4));
        assert!(empty_dice.frames.is_empty());
        assert_eq!(scene4.frames.len(), frames_before);

        // Mix 1 invalid shard (< 3 verts) and 1 valid shard (3 verts): faces.len() == 1.
        let bad_shard = scene4.create_visual_object("bad");
        scene4.link_frame(bad_shard, scene4.primary_sector);
        let good_shard = scene4.create_visual_object("good");
        scene4.link_frame(good_shard, scene4.primary_sector);
        let mesh_id = scene4.create_mesh();
        scene4.meshes[mesh_id].lods.push(MeshLevel {
            vertices: vec![
                Vertex {
                    pos: Vec3::new(0.0, 0.0, 0.0),
                    normal: Vec3::new(0.0, 0.0, 1.0),
                    tex: Vec2::default(),
                },
                Vertex {
                    pos: Vec3::new(1.0, 0.0, 0.0),
                    normal: Vec3::new(0.0, 0.0, 1.0),
                    tex: Vec2::default(),
                },
                Vertex {
                    pos: Vec3::new(0.0, 1.0, 0.0),
                    normal: Vec3::new(0.0, 0.0, 1.0),
                    tex: Vec2::default(),
                },
            ],
            fgroups: vec![FaceGroup {
                material: None,
                faces: vec![TriFace::new(0, 1, 2)],
            }],
            mesh_flags: 0,
            bbox: BBox::default(),
            ref_count: 1,
        });
        scene4.frames[good_shard].mesh = Some(mesh_id);
        let mut mixed_dice = GlassDice {
            frames: Vec::new(),
            objs: vec![
                GlassDiceObj {
                    frame: Some(bad_shard),
                    ..GlassDiceObj::default()
                },
                GlassDiceObj {
                    frame: Some(good_shard),
                    ..GlassDiceObj::default()
                },
            ],
            num_objs: 2,
        };
        assert!(prepare_glass_single_object(&mut mixed_dice, &mut scene4));
        assert_eq!(mixed_dice.frames.len(), 1);
        let merged_mesh = scene4.frames[mixed_dice.frames[0]].mesh.unwrap();
        let lod = &scene4.meshes[merged_mesh].lods[0];
        assert_eq!(lod.vertices.len(), 3);
        assert_eq!(lod.fgroups[0].faces.len(), 1);
        assert_eq!(lod.fgroups[0].faces[0], TriFace::new(2, 1, 0));

        // #5: cut_mesh stops before exceeding u16::MAX vertices.
        let mut scene5 = SceneStore::default();
        let big_frm = scene5.create_visual_object("big_glass");
        let big_mesh = scene5.create_mesh();
        let big_verts = vec![
            Vertex {
                pos: Vec3::new(0.0, 0.0, 0.0),
                normal: Vec3::new(0.0, 0.0, 1.0),
                tex: Vec2::default(),
            },
            Vertex {
                pos: Vec3::new(0.1, 0.0, 0.0),
                normal: Vec3::new(0.0, 0.0, 1.0),
                tex: Vec2::default(),
            },
            Vertex {
                pos: Vec3::new(0.0, 0.1, 0.0),
                normal: Vec3::new(0.0, 0.0, 1.0),
                tex: Vec2::default(),
            },
        ];
        let big_faces = vec![TriFace::new(0, 1, 2); 22_000];
        scene5.meshes[big_mesh].lods.push(MeshLevel {
            vertices: big_verts,
            fgroups: vec![FaceGroup {
                material: None,
                faces: big_faces,
            }],
            mesh_flags: 0,
            bbox: BBox::default(),
            ref_count: 1,
        });
        scene5.frames[big_frm].mesh = Some(big_mesh);
        let mat5 = scene5.create_material();
        let mut out_faces = Vec::new();
        let mut out_verts = Vec::new();
        let mut rng5 = MsvcRng::new(7);
        assert!(BreakPlainGlass::cut_mesh(
            big_frm,
            &mut out_faces,
            &mut out_verts,
            mat5,
            &Mat4::IDENTITY,
            &mut scene5,
            &mut rng5,
        ));
        assert!(out_verts.len() <= u16::MAX as usize);
        assert_eq!(out_faces.len(), (u16::MAX as usize) / 3);
        for f in &out_faces {
            assert!((f.vi[0] as usize) < out_verts.len());
            assert!((f.vi[1] as usize) < out_verts.len());
            assert!((f.vi[2] as usize) < out_verts.len());
        }

        // #6 & #22: BreakPlainGlass::break_glass fallback ground is pos.y - 10000 (not +10000),
        // and BreakPlainGlass::tick safely clamps pool_size > pool.len() and wraps pool_last.
        let mut scene6 = SceneStore {
            ground_plane_y: None,
            ..SceneStore::default()
        };
        let (glass_frm, _) = make_quad_glass_frame(&mut scene6, Vec3::new(0.0, 2.0, 0.0));
        let mut glass6 = BreakPlainGlass::default();
        assert!(glass6.init(2));
        glass6.pool_size = 10; // intentionally larger than pool.len() == 2
        glass6.pool_last = 7; // intentionally out of bounds
        let mut rng6 = MsvcRng::new(11);
        glass6.break_glass(glass_frm, None, "g.wav", false, &mut scene6, &mut rng6);
        assert_eq!(glass6.dices.len(), 1);
        for obj in &glass6.dices[0].objs {
            assert!(
                obj.ground.y < -9000.0,
                "expected fallback ground below glass, got {}",
                obj.ground.y
            );
        }
        // Mark all shards inactive so tick moves the dice into the pool immediately.
        for obj in &mut glass6.dices[0].objs {
            obj.active = false;
        }
        glass6.tick(16, &mut scene6, &mut rng6);
        assert!(glass6.dices.is_empty());
        assert!(glass6.pool_last < glass6.pool.len());

        // #24: MenuComponent::is_over_active rejects NaN/Inf bounds and cursor coords.
        let bad_comp = MenuComponent {
            x: f32::NAN,
            y: 0.0,
            sx: 100.0,
            sy: 100.0,
            ..MenuComponent::default()
        };
        assert!(!bad_comp.is_over_active(10.0, 10.0));
        let inf_comp = MenuComponent {
            x: 0.0,
            y: 0.0,
            sx: f32::INFINITY,
            sy: 100.0,
            ..MenuComponent::default()
        };
        assert!(!inf_comp.is_over_active(10.0, 10.0));
        let ok_comp = MenuComponent {
            x: 10.0,
            y: 20.0,
            sx: 50.0,
            sy: 30.0,
            ..MenuComponent::default()
        };
        assert!(ok_comp.is_over_active(10.0, 20.0));
        assert!(ok_comp.is_over_active(60.0, 50.0));
        assert!(!ok_comp.is_over_active(61.0, 50.0));
        assert!(!ok_comp.is_over_active(f32::NAN, 25.0));

        // #38: Console::render guards Inf * 0.0 = NaN when scrn_sy * self.sx overflows.
        let mut con = Console::new();
        con.sx = f32::MAX;
        con.text_lines.push(ConsoleLine::new(" "));
        let mut ctx = ConsoleRenderCtx::new(800, 600);
        con.render(&mut ctx);
        assert!(ctx.draw_batches.is_empty());
        // Also when size * glyph.width overflows to Inf with finite size and glyph.width.
        con.sx = 1e30;
        ctx.font_table[b'A' as usize] = FontChar {
            left: 0.0,
            top: 0.0,
            right: 0.1,
            bottom: 0.1,
            width: 1e30,
        };
        con.text_lines = vec![ConsoleLine::new("A")];
        con.render(&mut ctx);
        assert!(ctx.draw_batches.is_empty());

        // #38: DebrisSystem::generate_flash guards speed_range / time_range float overflow.
        let mut debris = DebrisSystem::default();
        let mut rng_d = MsvcRng::new(5);
        debris.generate_flash(
            &FlashInit {
                count: 4,
                pos: Vec3::ZERO,
                drift: None,
                dir: Vec3::new(0.0, 1.0, 0.0),
                dir_spread: 0.1,
                pos_spread: 0.1,
                speed_min: -f32::MAX,
                speed_max: f32::MAX,
                time_min: 0.1,
                time_max: 1.0,
            },
            &mut rng_d,
        );
        assert!(debris.flashes.is_empty());
        debris.generate_flash(
            &FlashInit {
                count: 4,
                pos: Vec3::ZERO,
                drift: None,
                dir: Vec3::new(0.0, 1.0, 0.0),
                dir_spread: 0.1,
                pos_spread: 0.1,
                speed_min: 1.0,
                speed_max: 2.0,
                time_min: -f32::MAX,
                time_max: f32::MAX,
            },
            &mut rng_d,
        );
        assert!(debris.flashes.is_empty());

        // #38: CarcyclopediaMenu::on_key guards negative self.car on DIK_DOWN / DIK_UP.
        let mut env = CarcEnv::default();
        let mut menu = CarcyclopediaMenu {
            car: -5,
            cars: vec![1, 2],
            names: vec!["A".to_string(), "B".to_string()],
            ..CarcyclopediaMenu::default()
        };
        menu.on_key(DIK_DOWN, 0, &mut env);
        assert_eq!(menu.car, 0);
        menu.car = -3;
        menu.on_key(DIK_UP, 0, &mut env);
        assert_eq!(menu.car, 0);
    }
}
