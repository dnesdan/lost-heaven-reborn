#![forbid(unsafe_code)]
//! Game.exe Free Functions Part A (Game.exe) - ported from mafia-re.
//!
//! Covers 43 free functions from `Game.exe`:
//! - Scene & frame helpers (`transparent_model`, `unlink_all_frame_child`)
//! - Vehicle enumeration callbacks (`cb_enum_roof`, `cb_enum_prop`, `cb_enum_lights`, `cb_enum_deform`)
//! - Crash object builders (`model_collisions_off`, `create_crash_actors`, `create_crash_model`, `do_change`)
//! - Human movement helpers (`human_look_to`, `human_move_to`)
//! - Particle direction spread (`spread_dir`)
//! - Script patch file I/O (`load_patch_file`, `read_patch_string`, `unload_patch_files`)
//! - Scalar/vector math helpers (`max_f32`, `max_i32`, `min_u32`, `scalar_mul_vec3`, `get_bound_points_2d`, `up_cross`, `cross_up`)
//! - Input conversion (`wide_to_char`)
//! - Console registry & font (`console_reg`, `console_unreg`, `console_render`, `create_font_texture`, `consoles_init`, `consoles_done`)
//! - Racing loop, podium & menu flow (`open_menu_scene`, `play_movie`, `start_podium_cutscene`, `end_podium_cutscene`, `game_loop_single_1`, `run_racing`, `execute_racing_menu`, `racing_misse06`, `racing_misse06_execute_loop`)
//! - Pathweb & racing geometry (`std_vect_copy`, `nodeproc`, `get_segment_id_from_car_id_g`, `prusecik_primek`)

use std::collections::{HashMap, VecDeque};
use std::f32::consts::{PI, TAU};
use std::ops::{Add, Sub};

// ============================================================================
// Constants
// ============================================================================

/// Engine marginal-zero threshold (`MRG_ZERO` in `ls3df.h`).
pub const MRG_ZERO: f32 = 1e-8;
/// IEEE-754 bit pattern of `MRG_ZERO` (`MRG_ZERO_BITMASK` in `ls3df.h`).
pub const MRG_ZERO_BITMASK: u32 = 0x322b_cc77;
/// Two-pi constant used for angular phase wraps (`6.283185f` in `C_car_ex.cpp`).
pub const PHASE_TWO_PI: f32 = TAU;
/// Maximum recursion depth for frame hierarchy traversals.
const MAX_FRAME_DEPTH: usize = 256;
/// Maximum recursion depth for `nodeproc` graph searches.
const MAX_NODEPROC_DEPTH: usize = 256;
/// Maximum single patch string length accepted by `load_patch_file` / `read_patch_string`.
pub const MAX_PATCH_STRING_LEN: usize = 4 * 1024 * 1024;
/// Maximum patch entries accepted from a single patch file.
pub const MAX_PATCH_ENTRIES: usize = 65_536;
/// Maximum opponents spawned in `racing_misse06`.
pub const MAX_RACE_OPPONENTS: usize = 20;
/// Default safety cap on loop iterations in racing loop / menu runners.
pub const DEFAULT_MAX_LOOP_STEPS: usize = 100_000;

/// Collision header disabled flag (`COLLHF_DISABLED`).
pub const COLLHF_DISABLED: u32 = 0x1;
/// Dynamic collision OBB type (`DYNCOLL_OBB`).
pub const DYNCOLL_OBB: u32 = 0x40;
/// Graphics option level medium (`OPTION_MEDIUM`).
pub const OPTION_MEDIUM: u32 = 1;
/// Graphics option level high (`OPTION_HIGH`).
pub const OPTION_HIGH: u32 = 2;
/// Projector additive-fade mode (`PROJECTOR_MODE_ADD_FADE`).
pub const PROJECTOR_MODE_ADD_FADE: u32 = 2;
/// Texture flag `ITC_USE_ALPHA`.
pub const ITC_USE_ALPHA: u32 = 0x2;
/// Alpha test render state (`ALPHASTATE_TEST`).
pub const ALPHASTATE_TEST: u32 = 3;
/// Console vertex batch capacity (`CONSOLE_MAX_VERTS`).
pub const CONSOLE_MAX_VERTS: usize = 1000;

/// Console registration flag: clear lines after rendering (`CONREG_CLEAR`).
pub const CONREG_CLEAR: u32 = 0x1;
/// Console registration flag: render even when global `_is_on_` is 0 (`CONREG_RENDER`).
pub const CONREG_RENDER: u32 = 0x2;

/// Crash object property flags (`CRASHF_*` in `C_crash_obj.h`).
pub const CRASHF_HEALTH: u32 = 0x1;
pub const CRASHF_GLASS: u32 = 0x2;
pub const CRASHF_DEBRIS: u32 = 0x4;
pub const CRASHF_FIRE: u32 = 0x8;
pub const CRASHF_SPARKS: u32 = 0x10;
pub const CRASHF_EXPLODE: u32 = 0x20;
pub const CRASHF_MODEL: u32 = 0x40;
pub const CRASHF_PARTICLE: u32 = 0x80;
pub const CRASHF_DESTROY: u32 = 0x8000;

/// Human animation IDs (`C_actor.cpp`).
pub const ANIM_LEFT1: u32 = 0x0008;
pub const ANIM_RIGHT1: u32 = 0x0009;
pub const ANIM_TURN1: u32 = 0x000a;

/// Script patch chunk ID (`CT_PROG_CHANGES` in `C_program.cpp`).
pub const CT_PROG_CHANGES: u16 = 0x64;

/// Pathweb flags (`WEBF_*` in `pathweb.h`).
pub const WEBF_ONEWAY: u16 = 0x80;
pub const WEBF_BLOCKED: u16 = 0x4000;
pub const WEB_NONE: u16 = 0xffff;

/// Racing constants (`racing.h`, `g_m_race.h`, `g_m_func.h`, `multiloop.cpp`).
pub const RACING_MISSION_NUMBER: i32 = 0x75b3;
pub const RACE_TYPE_CHAMPIONSHIP: i32 = 1;
pub const RACE_TYPE_SINGLE: i32 = 2;
pub const RACE_TYPE_REPLAY: i32 = 3;
pub const RACE_MODE_PRACTICE: i32 = 1;
pub const RACE_MODE_QUALIFYING: i32 = 2;
pub const RACE_MODE_RACE: i32 = 3;

pub const GAMEMENU_RESULT_EXIT: u32 = 0x21;
pub const GAMEMENU_RESULT_CONTROLS: u32 = 0x22;
pub const GAMEMENURACING_RESULT_SKIP: u32 = 0x23;
pub const GAMEMENU_RESULT_RESUME: u32 = 0x24;

pub const RACEMENU_RESULT_EXIT: u32 = 0x27;
pub const RACEMENU_RESULT_PRACTICE: u32 = 0x2a;
pub const RACEMENU_RESULT_QUALIFY: u32 = 0x2b;
pub const RACEMENU_RESULT_RACE: u32 = 0x2c;
pub const RACEMENU_RESULT_REPLAY: u32 = 0x2d;
pub const RACEMENU_RESULT_NONE: u32 = 0x100001;

pub const INDF_WIDESCREEN: u32 = 0x10;
pub const DIK_ESCAPE: u8 = 0x01;
pub const DIK_SPACE: u8 = 0x39;
pub const CTRL_REPLACE_CAR: usize = 20;

// ============================================================================
// Math & Deterministic RNG Types
// ============================================================================

/// 2D vector matching `S_vector2`.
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

    pub fn dot(self, other: Self) -> f32 {
        self.x * other.x + self.y * other.y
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

    pub fn scale(self, f: f32) -> Self {
        Self::new(self.x * f, self.y * f)
    }

    pub fn normalize(&mut self) {
        let len = self.magnitude();
        if len.is_finite() && len > MRG_ZERO {
            self.x /= len;
            self.y /= len;
        }
    }
}

/// 3D vector matching `S_vector`.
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

    pub fn zero(&mut self) {
        self.x = 0.0;
        self.y = 0.0;
        self.z = 0.0;
    }

    pub fn is_finite(self) -> bool {
        self.x.is_finite() && self.y.is_finite() && self.z.is_finite()
    }

    pub fn scale(self, f: f32) -> Self {
        Self::new(self.x * f, self.y * f, self.z * f)
    }

    pub fn mul_components(self, other: Self) -> Self {
        Self::new(self.x * other.x, self.y * other.y, self.z * other.z)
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

    pub fn magnitude(self) -> f32 {
        let sq = self.square();
        if !sq.is_finite() || is_mrg_zero_less(sq) {
            return 0.0;
        }
        if (sq - 1.0).abs() < MRG_ZERO {
            return 1.0;
        }
        sq.sqrt()
    }

    /// Normalizes in place matching `S_vector::Normalize`.
    pub fn normalize(&mut self) {
        if !self.is_finite() {
            *self = Self::new(0.0, 1.0, 0.0);
            return;
        }
        let sq = self.square();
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

    /// Transforms this point by a row-vector 4x4 matrix (`v * m`).
    pub fn transform_point(self, m: &Mat4) -> Self {
        Self::new(
            self.x * m.m[0][0] + self.y * m.m[1][0] + self.z * m.m[2][0] + m.m[3][0],
            self.x * m.m[0][1] + self.y * m.m[1][1] + self.z * m.m[2][1] + m.m[3][1],
            self.x * m.m[0][2] + self.y * m.m[1][2] + self.z * m.m[2][2] + m.m[3][2],
        )
    }

    /// Rotates this vector by the upper-left 3x3 of a row-vector matrix (`RotateByMatrix`).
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

    fn add(self, other: Self) -> Self {
        Self::new(self.x + other.x, self.y + other.y, self.z + other.z)
    }
}

impl Sub for Vec3 {
    type Output = Self;

    fn sub(self, other: Self) -> Self {
        Self::new(self.x - other.x, self.y - other.y, self.z - other.z)
    }
}

/// Quaternion matching `S_quat` (`s` scalar, `v` vector part).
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

    /// Converts this quaternion to a 4x4 row-vector rotation matrix (`S_quat::RotationMatrix`).
    pub fn rotation_matrix(self) -> Mat4 {
        let (x, y, z, w) = (self.v.x, self.v.y, self.v.z, self.s);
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

    /// Rotates the quaternion's vector axis by the upper-left 3x3 of `mat` (`S_quat::RotateByMatrix`).
    pub fn rotate_by_matrix(&mut self, mat: &Mat4) {
        self.v = self.v.rotate_by_matrix(mat);
    }
}

/// 4x4 row-major matrix matching `S_matrix`.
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

    pub fn set_translation(&mut self, pos: Vec3) {
        self.m[3][0] = pos.x;
        self.m[3][1] = pos.y;
        self.m[3][2] = pos.z;
    }

    pub fn translation(&self) -> Vec3 {
        Vec3::new(self.m[3][0], self.m[3][1], self.m[3][2])
    }

    /// Computes the inverse of an affine 4x4 matrix, guarding near-singular determinants.
    pub fn invert(&mut self) -> bool {
        let a = self.m[0][0];
        let b = self.m[0][1];
        let c = self.m[0][2];
        let d = self.m[1][0];
        let e = self.m[1][1];
        let f = self.m[1][2];
        let g = self.m[2][0];
        let h = self.m[2][1];
        let i = self.m[2][2];

        let c00 = e * i - f * h;
        let c01 = -(d * i - f * g);
        let c02 = d * h - e * g;
        let det = a * c00 + b * c01 + c * c02;
        if !det.is_finite() || det.abs() < MRG_ZERO {
            return false;
        }
        let inv_det = 1.0 / det;
        let r00 = c00 * inv_det;
        let r01 = -(b * i - c * h) * inv_det;
        let r02 = (b * f - c * e) * inv_det;
        let r10 = c01 * inv_det;
        let r11 = (a * i - c * g) * inv_det;
        let r12 = -(a * f - c * d) * inv_det;
        let r20 = c02 * inv_det;
        let r21 = -(a * h - b * g) * inv_det;
        let r22 = (a * e - b * d) * inv_det;

        let tx = self.m[3][0];
        let ty = self.m[3][1];
        let tz = self.m[3][2];
        let itx = -(tx * r00 + ty * r10 + tz * r20);
        let ity = -(tx * r01 + ty * r11 + tz * r21);
        let itz = -(tx * r02 + ty * r12 + tz * r22);

        self.m = [
            [r00, r01, r02, 0.0],
            [r10, r11, r12, 0.0],
            [r20, r21, r22, 0.0],
            [itx, ity, itz, 1.0],
        ];
        true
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

/// Deterministic MSVC-compatible LCG RNG for `rnd()` calls.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DeterministicRng {
    state: u32,
}

impl Default for DeterministicRng {
    fn default() -> Self {
        Self::new(1)
    }
}

impl DeterministicRng {
    pub const fn new(seed: u32) -> Self {
        Self { state: seed }
    }

    pub fn next_rand(&mut self) -> u32 {
        self.state = self.state.wrapping_mul(214_013).wrapping_add(2_531_011);
        (self.state >> 16) & 0x7fff
    }

    /// Matches `float rnd()` (`rand() / (float)RAND_MAX`).
    pub fn next_unit(&mut self) -> f32 {
        self.next_rand() as f32 / 32767.0
    }
}

/// Matches `IsAbsMrgZero(float f)` in `ls3df.h`.
pub fn is_abs_mrg_zero(f: f32) -> bool {
    f.is_finite() && f.abs().to_bits() < MRG_ZERO_BITMASK
}

/// Matches `IsMrgZeroLess(float f)` in `ls3df.h`.
pub fn is_mrg_zero_less(f: f32) -> bool {
    f.is_finite() && (f <= 0.0 || f.to_bits() < MRG_ZERO_BITMASK)
}

/// Matches `AngleTo2(const S_vector2 &a, const S_vector2 &b)` in `C_actor.cpp`.
pub fn angle_to_2(a: Vec2, b: Vec2) -> f32 {
    if !a.x.is_finite() || !a.y.is_finite() || !b.x.is_finite() || !b.y.is_finite() {
        return 0.0;
    }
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

/// Matches `RotateDir(S_vector &v, float angle)` in `C_actor.cpp`.
pub fn rotate_dir(v: &mut Vec3, angle: f32) {
    if !angle.is_finite() || !v.is_finite() {
        return;
    }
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

/// Parses a leading C-style decimal floating-point number (like `atof`) from ASCII bytes.
fn parse_c_float(input: &str) -> f32 {
    let s = input.trim_start();
    let bytes = s.as_bytes();
    let mut idx = 0;
    if idx < bytes.len() && (bytes[idx] == b'+' || bytes[idx] == b'-') {
        idx += 1;
    }
    let mut has_digits = false;
    while idx < bytes.len() && bytes[idx].is_ascii_digit() {
        has_digits = true;
        idx += 1;
    }
    if idx < bytes.len() && bytes[idx] == b'.' {
        idx += 1;
        while idx < bytes.len() && bytes[idx].is_ascii_digit() {
            has_digits = true;
            idx += 1;
        }
    }
    if !has_digits {
        return 0.0;
    }
    let end_mantissa = idx;
    if idx < bytes.len() && (bytes[idx] == b'e' || bytes[idx] == b'E') {
        idx += 1;
        if idx < bytes.len() && (bytes[idx] == b'+' || bytes[idx] == b'-') {
            idx += 1;
        }
        let exp_start = idx;
        while idx < bytes.len() && bytes[idx].is_ascii_digit() {
            idx += 1;
        }
        if idx == exp_start {
            idx = end_mantissa;
        }
    }
    let parsed = s[..idx].parse::<f32>().unwrap_or(0.0);
    if parsed.is_finite() {
        parsed
    } else {
        0.0
    }
}

/// Parses leading ASCII digits (like `atoi` on an unsigned digit run).
fn parse_c_uint_prefix(input: &str) -> i32 {
    let bytes = input.as_bytes();
    let mut idx = 0;
    while idx < bytes.len() && bytes[idx].is_ascii_digit() {
        idx += 1;
    }
    if idx == 0 {
        return 0;
    }
    input[..idx].parse::<i32>().unwrap_or(i32::MAX)
}

// ============================================================================
// Scene Graph, Frame, Mesh, Collision & Game Infrastructure
// ============================================================================

/// Frame type matching `I3D_FRAME_TYPE`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum FrameType {
    #[default]
    Null,
    Visual,
    Light,
    Camera,
    Sound,
    Sector,
    Dummy,
    Target,
    User,
    Model,
    Joint,
    Volume,
    Occluder,
}

/// Visual subtype matching `I3D_VISUAL_TYPE`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum VisualType {
    #[default]
    None,
    Object,
    Projector,
    PartBase,
}

/// Enumeration return code matching `I3DENUMRET`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EnumRet {
    Ok,
    Cancel,
}

/// Scene frame node used across frame-based helpers.
#[derive(Debug, Clone, PartialEq)]
pub struct SceneFrame {
    pub id: usize,
    pub name: String,
    pub file_name: String,
    pub property: String,
    pub frame_type: FrameType,
    pub visual_type: VisualType,
    pub parent: Option<usize>,
    pub children: Vec<usize>,
    pub on: bool,
    pub pos: Vec3,
    pub rot: Quat,
    pub scale: Vec3,
    pub world_pos: Vec3,
    pub world_rot: Quat,
    pub world_scale: Vec3,
    pub world_matrix: Mat4,
    pub hr_bbox: BBox,
    pub dummy_bbox: BBox,
    pub mesh_id: Option<usize>,
    pub sector_id: Option<usize>,
    pub projector_mode: u32,
    pub projector_color: Vec3,
    pub projector_texture: Option<String>,
    pub projector_orthogonal: bool,
    pub ref_count: u32,
    pub updated: bool,
    pub released: bool,
}

impl Default for SceneFrame {
    fn default() -> Self {
        Self {
            id: 0,
            name: String::new(),
            file_name: String::new(),
            property: String::new(),
            frame_type: FrameType::Null,
            visual_type: VisualType::None,
            parent: None,
            children: Vec::new(),
            on: true,
            pos: Vec3::ZERO,
            rot: Quat::IDENTITY,
            scale: Vec3::new(1.0, 1.0, 1.0),
            world_pos: Vec3::ZERO,
            world_rot: Quat::IDENTITY,
            world_scale: Vec3::new(1.0, 1.0, 1.0),
            world_matrix: Mat4::IDENTITY,
            hr_bbox: BBox::default(),
            dummy_bbox: BBox::default(),
            mesh_id: None,
            sector_id: None,
            projector_mode: 0,
            projector_color: Vec3::ZERO,
            projector_texture: None,
            projector_orthogonal: false,
            ref_count: 1,
            updated: false,
            released: false,
        }
    }
}

impl SceneFrame {
    /// Forward direction (+Z rotated by `rot`), matching `I3D_frame::GetDir`.
    pub fn dir(&self) -> Vec3 {
        let m = self.rot.rotation_matrix();
        let mut d = Vec3::new(m.m[2][0], m.m[2][1], m.m[2][2]);
        d.normalize();
        d
    }
}

/// Arena-based scene graph for safe frame hierarchy manipulation.
#[derive(Debug, Clone, Default)]
pub struct SceneGraph {
    pub frames: Vec<SceneFrame>,
    pub primary_sector: Option<usize>,
    pub transparent_objects: Vec<(usize, u32)>,
}

impl SceneGraph {
    pub fn add_frame(&mut self, mut frame: SceneFrame) -> usize {
        let id = self.frames.len();
        frame.id = id;
        self.frames.push(frame);
        id
    }

    pub fn link_child(&mut self, child_id: usize, parent_id: Option<usize>) {
        if child_id >= self.frames.len() {
            return;
        }
        if let Some(old_parent) = self.frames[child_id].parent.take() {
            if let Some(pf) = self.frames.get_mut(old_parent) {
                pf.children.retain(|&c| c != child_id);
            }
        }
        if let Some(new_parent) = parent_id {
            if new_parent < self.frames.len() && new_parent != child_id {
                self.frames[child_id].parent = Some(new_parent);
                let pf = &mut self.frames[new_parent];
                if !pf.children.contains(&child_id) {
                    pf.children.push(child_id);
                }
            }
        }
    }

    pub fn debustize_frame(&mut self, frame_id: usize) {
        self.debustize_frame_depth(frame_id, 0);
    }

    fn debustize_frame_depth(&mut self, frame_id: usize, depth: usize) {
        if depth >= MAX_FRAME_DEPTH || frame_id >= self.frames.len() {
            return;
        }
        if self.frames[frame_id].frame_type == FrameType::Visual {
            self.frames[frame_id].projector_mode = 0;
        }
        let children = self.frames[frame_id].children.clone();
        for child_id in children.into_iter().rev() {
            self.debustize_frame_depth(child_id, depth + 1);
        }
    }
}

// ============================================================================
// 1. TransparentModel (0x2b60) & 2. UnlinkAllFrameChild (0x87b0)
// ============================================================================

/// Marks visual object children of a model for timed transparency fade-in (700 ms).
///
/// Ported from `TransparentModel` (`game/mission/m_cache.cpp`, VA `0x00402b60`).
pub fn transparent_model(scene: &mut SceneGraph, frame_id: usize, on: bool) {
    transparent_model_inner(scene, frame_id, on, 0);
}

fn transparent_model_inner(scene: &mut SceneGraph, frame_id: usize, on: bool, depth: usize) {
    if depth >= MAX_FRAME_DEPTH || frame_id >= scene.frames.len() {
        return;
    }
    if on {
        let frm = &scene.frames[frame_id];
        let raw_size = frm.hr_bbox.max.sub(frm.hr_bbox.min);
        let scale_y = frm.world_scale.y;
        if !raw_size.is_finite() || !scale_y.is_finite() {
            return;
        }
        let size = raw_size.scale(scale_y);
        if size.x < 2.0 && size.y < 2.0 && size.z < 2.0 {
            return;
        }
    }
    let children = scene.frames[frame_id].children.clone();
    for child_id in children.into_iter().rev() {
        transparent_model_inner(scene, child_id, false, depth + 1);
        if let Some(child) = scene.frames.get(child_id) {
            if child.frame_type == FrameType::Visual && child.visual_type == VisualType::Object {
                scene.transparent_objects.push((child_id, 700));
            }
        }
    }
}

/// Unlinks every direct child of `frame_id` from its parent.
///
/// Ported from `UnlinkAllFrameChild` (`game/actors/C_actor.cpp`, VA `0x004087b0`).
pub fn unlink_all_frame_child(scene: &mut SceneGraph, frame_id: usize) -> usize {
    if frame_id >= scene.frames.len() {
        return 0;
    }
    let children = std::mem::take(&mut scene.frames[frame_id].children);
    let count = children.len();
    for child_id in children {
        if let Some(child) = scene.frames.get_mut(child_id) {
            child.parent = None;
        }
    }
    count
}

// ============================================================================
// 3. CbEnumRoof (0x2cd80)
// ============================================================================

/// Collects frames whose property contains `[DEFORM ROOF...]` into `roofs`.
///
/// Ported from `CbEnumRoof` (`game/vehicles/C_car.cpp`, VA `0x0042cd80`).
pub fn cb_enum_roof(frame: &SceneFrame, roofs: &mut Vec<usize>) -> EnumRet {
    let bytes = frame.property.as_bytes();
    let len = bytes.len();
    if len > 11 {
        let mut i = 0;
        while i < len && bytes[i] != b'[' {
            i += 1;
        }
        if i < len {
            i += 1;
            let start = i;
            while i < len && bytes[i] != b']' {
                i += 1;
            }
            if i < len {
                let n = i - start;
                let inner = &bytes[start..i];
                if n >= 11 && inner.starts_with(b"DEFORM ROOF") {
                    roofs.push(frame.id);
                }
            }
        }
    }
    EnumRet::Ok
}

// ============================================================================
// 4. cbEnumProp (0x2e4b0)
// ============================================================================

/// Exhaust top entry extracted from `~E` frame property (`S_exh_top`).
#[derive(Debug, Clone, PartialEq)]
pub struct CarExExhaustTop {
    pub frame_id: usize,
    pub phase: f32,
    pub rot: Quat,
}

/// Animated flap entry extracted from `~C` frame property (`S_clap`).
#[derive(Debug, Clone, PartialEq)]
pub struct CarExClap {
    pub frame_id: usize,
    pub rotate: bool,
    pub axis: Vec3,
    pub phase: f32,
    pub amplitude: f32,
    pub pos: Vec3,
    pub rot: Quat,
}

/// Dynamic collision OBB entry extracted from `~DCC` dummy frames (`S_dyn_coll`).
#[derive(Debug, Clone, PartialEq)]
pub struct CarExDynColl {
    pub frame_id: usize,
    pub coll_type: u32,
    pub bbox: BBox,
    pub bsphere: BSphere,
    pub flags: u32,
    pub matrix: Mat4,
    pub inv_matrix: Mat4,
}

/// Target truck state populated by `cb_enum_prop` (`C_car_ex`).
#[derive(Debug, Clone, Default)]
pub struct CarExState {
    pub exh_tops: Vec<CarExExhaustTop>,
    pub claps: Vec<CarExClap>,
    pub has_truck_pos: bool,
    pub truck_pos: Vec3,
    pub truck_dir: Vec3,
    pub dyn_colls: Option<Vec<usize>>,
    pub dcs: Vec<CarExDynColl>,
}

/// Walks a `C_car_ex` model's frame hierarchy to extract `~E`, `~C`, `~DCS`, and `~DCC` parts.
///
/// Ported from `cbEnumProp` (`game/vehicles/C_car_ex.cpp`, VA `0x0042e4b0`).
pub fn cb_enum_prop(
    scene: &SceneGraph,
    frame_id: usize,
    car: &mut CarExState,
    rng: &mut DeterministicRng,
) {
    cb_enum_prop_inner(scene, frame_id, car, rng, 0);
}

fn cb_enum_prop_inner(
    scene: &SceneGraph,
    frame_id: usize,
    car: &mut CarExState,
    rng: &mut DeterministicRng,
    depth: usize,
) {
    if depth >= MAX_FRAME_DEPTH {
        return;
    }
    let Some(frm) = scene.frames.get(frame_id) else {
        return;
    };
    let prop = frm.property.as_str();
    if !prop.is_empty() {
        if prop.contains("~E") {
            car.exh_tops.push(CarExExhaustTop {
                frame_id,
                phase: rng.next_unit() * PHASE_TWO_PI,
                rot: frm.rot,
            });
        }
        if let Some(pos_c) = prop.find("~C") {
            let after_tag = &prop.as_bytes()[pos_c + 2..];
            let (rotate, axis, consumed) = match after_tag.first().copied() {
                Some(b'X' | b'x') => (
                    false,
                    Vec3::new(1.0, rng.next_unit() * 0.4, rng.next_unit() * 0.4),
                    1usize,
                ),
                Some(b'Y' | b'y') => (
                    false,
                    Vec3::new(rng.next_unit() * 0.4, 1.0, rng.next_unit() * 0.4),
                    1usize,
                ),
                Some(b'Z' | b'z') => (
                    false,
                    Vec3::new(rng.next_unit() * 0.4, rng.next_unit() * 0.4, 1.0),
                    1usize,
                ),
                Some(b'R' | b'r') => {
                    let ax = match after_tag.get(1).copied() {
                        Some(b'X' | b'x') => Vec3::new(1.0, 0.0, 0.0),
                        Some(b'Y' | b'y') => Vec3::new(0.0, 1.0, 0.0),
                        Some(b'Z' | b'z') => Vec3::new(0.0, 0.0, 1.0),
                        _ => Vec3::ZERO,
                    };
                    let step = if after_tag.len() >= 2 { 2 } else { 1 };
                    (true, ax, step)
                }
                Some(_) => (false, Vec3::new(1.0, 1.0, 1.0), 1usize),
                None => (false, Vec3::new(1.0, 1.0, 1.0), 0usize),
            };
            let phase = rng.next_unit() * PHASE_TWO_PI;
            let num_start = (pos_c + 2 + consumed).min(prop.len());
            let rest = prop.get(num_start..).unwrap_or("");
            let num_slice = match rest.find('~') {
                Some(end) => &rest[..end],
                None => rest,
            };
            let raw_val = parse_c_float(num_slice);
            let amplitude = if rotate {
                raw_val * 0.017_45
            } else {
                raw_val * 0.001
            };
            car.claps.push(CarExClap {
                frame_id,
                rotate,
                axis,
                phase,
                amplitude,
                pos: frm.pos,
                rot: frm.rot,
            });
        }
        if prop.contains("~DCS") {
            car.has_truck_pos = true;
            car.truck_pos = frm.pos;
            car.truck_dir = frm.dir();
        }
        if prop.contains("~DCC") && frm.frame_type == FrameType::Dummy {
            if car.dyn_colls.is_none() {
                car.dyn_colls = Some(Vec::new());
            }
            let bb = frm.dummy_bbox;
            let scale = frm.scale;
            let scaled_min = bb.min.mul_components(scale);
            let scaled_max = bb.max.mul_components(scale);
            let r = if scaled_min.square() > scaled_max.square() {
                scaled_min.magnitude()
            } else {
                scaled_max.magnitude()
            };
            let mut matrix = frm.rot.rotation_matrix();
            matrix.set_translation(frm.pos);
            let mut inv_matrix = matrix;
            let _ = inv_matrix.invert();
            let dc_idx = car.dcs.len();
            car.dcs.push(CarExDynColl {
                frame_id,
                coll_type: DYNCOLL_OBB,
                bbox: BBox {
                    min: scaled_min,
                    max: scaled_max,
                },
                bsphere: BSphere {
                    pos: frm.pos,
                    radius: r,
                },
                flags: 0,
                matrix,
                inv_matrix,
            });
            if let Some(list) = car.dyn_colls.as_mut() {
                list.push(dc_idx);
            }
        }
    }
    for &child_id in frm.children.iter().rev() {
        cb_enum_prop_inner(scene, child_id, car, rng, depth + 1);
    }
}

// ============================================================================
// 5-8. Crash Objects: ModelColiisionsOFF (0x30ba0), CreateCrashActors (0x30c50),
//      CreateCrashModel (0x31710), DoChange (0x31a00)
// ============================================================================

/// Collision header linked to a frame (`g_collision_header`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CollisionHeader {
    pub frame_id: usize,
    pub flags: u32,
}

/// Collision store supporting frame lookup and hierarchy ray-hit testing.
#[derive(Debug, Clone, Default)]
pub struct CollisionRegistry {
    pub headers: Vec<CollisionHeader>,
    /// Optional scripted hit frame returned by `TestColHierarchy`.
    pub scripted_hierarchy_hit: Option<usize>,
}

/// Disables all collision headers associated with `frame_id` and its descendants.
///
/// Ported from `ModelColiisionsOFF` (`game/actors/C_crash_obj.cpp`, VA `0x00430ba0`).
pub fn model_collisions_off(
    scene: &SceneGraph,
    colls: &mut CollisionRegistry,
    frame_id: usize,
) -> usize {
    model_collisions_off_inner(scene, colls, frame_id, 0)
}

fn model_collisions_off_inner(
    scene: &SceneGraph,
    colls: &mut CollisionRegistry,
    frame_id: usize,
    depth: usize,
) -> usize {
    if depth >= MAX_FRAME_DEPTH || frame_id >= scene.frames.len() {
        return 0;
    }
    let mut disabled = 0usize;
    for header in &mut colls.headers {
        if header.frame_id == frame_id {
            header.flags |= COLLHF_DISABLED;
            disabled += 1;
        }
    }
    for &child_id in scene.frames[frame_id].children.iter().rev() {
        disabled += model_collisions_off_inner(scene, colls, child_id, depth + 1);
    }
    disabled
}

/// Template piece inside a cached crash model.
#[derive(Debug, Clone, Default)]
pub struct ModelPieceTemplate {
    pub name: String,
    pub frame_type: FrameType,
    pub visual_type: VisualType,
    pub property: String,
    pub world_pos: Vec3,
    pub children: Vec<ModelPieceTemplate>,
}

/// Model cache storing crash model hierarchies by filename.
#[derive(Debug, Clone, Default)]
pub struct CrashModelCache {
    pub models: HashMap<String, Vec<ModelPieceTemplate>>,
}

impl CrashModelCache {
    fn instantiate_into(&self, scene: &mut SceneGraph, name: &str) -> Option<usize> {
        let pieces = self.models.get(name)?;
        let model_id = scene.add_frame(SceneFrame {
            name: name.to_string(),
            file_name: name.to_string(),
            frame_type: FrameType::Model,
            ..SceneFrame::default()
        });
        for piece in pieces {
            Self::spawn_piece(scene, model_id, piece, 0);
        }
        Some(model_id)
    }

    fn spawn_piece(
        scene: &mut SceneGraph,
        parent_id: usize,
        tpl: &ModelPieceTemplate,
        depth: usize,
    ) {
        if depth >= MAX_FRAME_DEPTH {
            return;
        }
        let child_id = scene.add_frame(SceneFrame {
            name: tpl.name.clone(),
            frame_type: tpl.frame_type,
            visual_type: tpl.visual_type,
            property: tpl.property.clone(),
            world_pos: tpl.world_pos,
            ..SceneFrame::default()
        });
        scene.link_child(child_id, Some(parent_id));
        for sub in &tpl.children {
            Self::spawn_piece(scene, child_id, sub, depth + 1);
        }
    }
}

/// Physics box setup passed to `C_crash_obj::InitBox` (`S_THING_BOX`).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct ThingBox {
    pub weight: f32,
    pub friction: f32,
    pub velocity: Vec3,
}

/// Spawned temporary crash object (`C_crash_obj`).
#[derive(Debug, Clone, PartialEq)]
pub struct CrashObjectActor {
    pub frame_id: usize,
    pub flags: u32,
    pub health: f32,
    pub piece_weight: f32,
    pub has_physics: bool,
    pub crash_number: u8,
    pub model_name: Option<String>,
    pub particle: u8,
    pub material_id: u8,
    pub hit_sound: i32,
    pub material: i32,
    pub hit_sound_restart: bool,
    pub box_init: ThingBox,
    pub actors_found: bool,
}

impl CrashObjectActor {
    /// Initializes from a frame's `;...;` property string, matching `C_crash_obj::Init`.
    fn init_from_frame(
        scene: &mut SceneGraph,
        frame_id: usize,
        hydrants: &mut Vec<usize>,
    ) -> Option<Self> {
        let prop = scene.frames.get(frame_id)?.property.clone();
        let mut obj = Self {
            frame_id,
            flags: 0,
            health: 0.0,
            piece_weight: 10.0,
            has_physics: true,
            crash_number: 0,
            model_name: None,
            particle: 0,
            material_id: 0,
            hit_sound: 0,
            material: 0,
            hit_sound_restart: false,
            box_init: ThingBox::default(),
            actors_found: false,
        };
        if let Some(semi) = prop.find(';') {
            let after = &prop[semi..];
            let section = match after[1..].find(';') {
                Some(end) => &after[..=end],
                None => after,
            };
            let upper = section.to_ascii_uppercase();
            if upper.contains('G') {
                obj.flags |= CRASHF_GLASS;
            }
            if upper.contains('D') {
                obj.flags |= CRASHF_DEBRIS;
            }
            if upper.contains('F') {
                obj.flags |= CRASHF_FIRE;
            }
            if upper.contains('S') {
                obj.flags |= CRASHF_SPARKS;
            }
            if upper.contains('E') {
                obj.flags |= CRASHF_EXPLODE;
            }
            if upper.contains('+') {
                obj.flags |= CRASHF_MODEL;
            }
            if upper.contains('H') {
                hydrants.push(frame_id);
            }
            if upper.contains('Z') {
                obj.has_physics = false;
            }
            if let Some(pos) = upper.find('X') {
                obj.flags |= CRASHF_HEALTH;
                obj.health = parse_c_float(&upper[pos + 1..]);
            }
            if let Some(pos) = upper.find('M') {
                obj.piece_weight = parse_c_float(&upper[pos + 1..]);
            }
            if let Some(pos) = upper.find('N') {
                obj.material_id = parse_c_uint_prefix(&upper[pos + 1..]).clamp(0, 255) as u8;
            }
            if let Some(pos) = upper.find('L') {
                obj.flags |= CRASHF_PARTICLE;
                obj.particle = parse_c_uint_prefix(&upper[pos + 1..]).clamp(0, 255) as u8;
            }
            if let Some(pos) = upper.find('I') {
                obj.hit_sound = parse_c_uint_prefix(&upper[pos + 1..]);
            }
            if let Some(pos) = upper.find('V') {
                obj.material = parse_c_uint_prefix(&upper[pos + 1..]);
            }
            if let Some(pos) = upper.find('T') {
                obj.hit_sound_restart = parse_c_uint_prefix(&upper[pos + 1..]) != 0;
            }
        }
        if let Some(frm) = scene.frames.get_mut(frame_id) {
            frm.property.clear();
        }
        Some(obj)
    }

    fn set_model_file_name(&mut self, name: &str) {
        self.model_name = None;
        if (self.flags & CRASHF_MODEL) != 0 {
            self.model_name = Some(name.to_string());
        }
    }
}

/// Game-level state modified by crash object creation.
#[derive(Debug, Clone, Default)]
pub struct CrashGameContext {
    pub temporary_actors: Vec<CrashObjectActor>,
    pub hidden_frames: Vec<usize>,
    pub deleted_semaphores: Vec<usize>,
    pub deleted_telephones: Vec<usize>,
    pub hydrants: Vec<usize>,
}

/// Parameters for `create_crash_actors`.
#[derive(Debug, Clone)]
pub struct CrashActorsParams<'a> {
    pub frame_id: usize,
    pub pos: Vec3,
    pub dir: Vec3,
    pub power: f32,
    pub name: &'a str,
    pub numbered: bool,
    pub number: u8,
    pub levels: i32,
    pub all_roots: bool,
    pub physics: bool,
}

/// Parses a frame's crash-model property (`;...;`) for `.` (same model), `Z` (no physics), and `P<n>` (levels).
///
/// Ported from `DoChange` (`game/actors/C_crash_obj.cpp`, VA `0x00431a00`).
pub fn do_change(
    scene: &SceneGraph,
    frame_id: usize,
    levels: &mut i32,
    physics: &mut bool,
) -> bool {
    let mut target_id = frame_id;
    if let Some(frm) = scene.frames.get(frame_id) {
        if frm.frame_type == FrameType::Model {
            for &child_id in frm.children.iter().rev() {
                if let Some(child) = scene.frames.get(child_id) {
                    if child.frame_type == FrameType::Visual {
                        target_id = child_id;
                        break;
                    }
                }
            }
        }
    } else {
        *levels = 0;
        return true;
    }

    let mut ret = true;
    *levels = 0;
    let prop = scene
        .frames
        .get(target_id)
        .map(|f| f.property.as_str())
        .unwrap_or("");
    if let Some(semi) = prop.find(';') {
        let after = &prop[semi..];
        let section = match after[1..].find(';') {
            Some(end) => &after[..=end],
            None => after,
        };
        let upper = section.to_ascii_uppercase();
        if upper.contains('.') {
            ret = false;
        }
        if upper.contains('Z') {
            *physics = false;
        }
        if let Some(p_idx) = upper.find('P') {
            *levels = parse_c_uint_prefix(&upper[p_idx + 1..]);
        }
    }
    ret
}

/// Instantiates crash piece actors from a crash model and registers them as temporary actors.
///
/// Ported from `CreateCrashActors` (`game/actors/C_crash_obj.cpp`, VA `0x00430c50`).
pub fn create_crash_actors(
    scene: &mut SceneGraph,
    cache: &CrashModelCache,
    colls: &CollisionRegistry,
    game: &mut CrashGameContext,
    params: &CrashActorsParams<'_>,
) -> bool {
    let Some(src_frm) = scene.frames.get(params.frame_id).cloned() else {
        return false;
    };
    let Some(model_id) = cache.instantiate_into(scene, params.name) else {
        return false;
    };
    if let Some(model_frm) = scene.frames.get_mut(model_id) {
        model_frm.pos = src_frm.world_pos;
        model_frm.rot = src_frm.world_rot;
        model_frm.scale = src_frm.world_scale;
        model_frm.world_pos = src_frm.world_pos;
        model_frm.world_rot = src_frm.world_rot;
        model_frm.world_scale = src_frm.world_scale;
        model_frm.updated = true;
        model_frm.parent = None;
        model_frm.sector_id = scene.primary_sector;
    }

    let base_name = if let Some(dot) = params.name.rfind('.') {
        if params.numbered {
            let cut = params.name[..dot]
                .char_indices()
                .next_back()
                .map(|(idx, _)| idx)
                .unwrap_or(0);
            params.name[..cut].to_string()
        } else {
            format!("{}_c", &params.name[..dot])
        }
    } else {
        params.name.to_string()
    };

    let mut hit = colls
        .scripted_hierarchy_hit
        .filter(|&h| h < scene.frames.len());
    if let Some(mut h) = hit {
        let mut lv = params.levels;
        let mut steps = 0usize;
        while lv > 0 {
            let ftype = scene.frames[h].frame_type;
            if ftype == FrameType::Model || ftype == FrameType::Sector {
                break;
            }
            if let Some(parent) = scene.frames[h].parent {
                if parent >= scene.frames.len() || steps >= MAX_FRAME_DEPTH {
                    break;
                }
                h = parent;
                lv -= 1;
                steps += 1;
            } else {
                break;
            }
        }
        hit = Some(h);
    }

    scene.debustize_frame(model_id);
    let mut created_indices = Vec::new();
    create_crash_actor_walk(
        scene,
        game,
        CrashWalkArgs {
            cur_id: model_id,
            model_id,
            dir: params.dir,
            root_hit: hit,
            is_root: params.all_roots,
            base_name: &base_name,
            number: params.number,
            power: params.power,
            physics: params.physics,
            depth: 0,
        },
        &mut created_indices,
    );

    if let Some(model_frm) = scene.frames.get_mut(model_id) {
        model_frm.released = true;
    }
    for idx in created_indices.into_iter().rev() {
        if let Some(actor) = game.temporary_actors.get_mut(idx) {
            actor.actors_found = true;
        }
    }
    true
}

struct CrashWalkArgs<'a> {
    cur_id: usize,
    model_id: usize,
    dir: Vec3,
    root_hit: Option<usize>,
    is_root: bool,
    base_name: &'a str,
    number: u8,
    power: f32,
    physics: bool,
    depth: usize,
}

fn create_crash_actor_walk(
    scene: &mut SceneGraph,
    game: &mut CrashGameContext,
    args: CrashWalkArgs<'_>,
    created_indices: &mut Vec<usize>,
) {
    if args.depth >= MAX_FRAME_DEPTH || args.cur_id >= scene.frames.len() {
        return;
    }
    let is_root = args.is_root || args.root_hit == Some(args.cur_id);
    let child_dir = if is_root {
        args.dir.scale(0.6)
    } else {
        args.dir
    };
    let children = scene.frames[args.cur_id].children.clone();
    for child_id in children.into_iter().rev() {
        create_crash_actor_walk(
            scene,
            game,
            CrashWalkArgs {
                cur_id: child_id,
                model_id: args.model_id,
                dir: child_dir,
                root_hit: args.root_hit,
                is_root,
                base_name: args.base_name,
                number: args.number,
                power: args.power,
                physics: args.physics,
                depth: args.depth + 1,
            },
            created_indices,
        );
    }

    if scene.frames[args.cur_id].frame_type != FrameType::Visual {
        return;
    }
    scene.frames[args.cur_id].ref_count = scene.frames[args.cur_id].ref_count.saturating_add(1);
    let primary_sector = scene.primary_sector;
    scene.link_child(args.cur_id, primary_sector);
    if let Some(frm) = scene.frames.get_mut(args.cur_id) {
        frm.sector_id = primary_sector;
        frm.updated = true;
    }

    if let Some(mut obj) = CrashObjectActor::init_from_frame(scene, args.cur_id, &mut game.hydrants)
    {
        obj.has_physics &= args.physics;
        let mut box_cfg = ThingBox {
            weight: obj.piece_weight,
            friction: 0.45,
            velocity: Vec3::ZERO,
        };
        if is_root && obj.has_physics {
            let mut vel = args.dir;
            vel.normalize();
            let f = args.power * 0.5;
            if f.is_finite() && obj.piece_weight.is_finite() && obj.piece_weight.abs() > MRG_ZERO {
                box_cfg.velocity = vel.scale(f / obj.piece_weight);
            }
        }
        obj.box_init = box_cfg;
        obj.set_model_file_name(args.base_name);
        obj.crash_number = args.number;
        obj.health -= 2.0;
        let idx = game.temporary_actors.len();
        game.temporary_actors.push(obj);
        created_indices.push(idx);
    } else {
        scene.link_child(args.cur_id, None);
        if let Some(frm) = scene.frames.get_mut(args.cur_id) {
            frm.released = true;
        }
    }
}

/// Impact parameters passed to `create_crash_model`.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct CrashImpact {
    pub pos: Vec3,
    pub dir: Vec3,
    pub power: f32,
}

/// Replaces a hit model frame with its crash model, disabling collisions and hiding the original.
///
/// Ported from `CreateCrashModel` (`game/actors/C_crash_obj.cpp`, VA `0x00431710`).
pub fn create_crash_model(
    scene: &mut SceneGraph,
    cache: &CrashModelCache,
    colls: &mut CollisionRegistry,
    game: &mut CrashGameContext,
    frame_id: usize,
    impact: CrashImpact,
) -> bool {
    if frame_id >= scene.frames.len() {
        return false;
    }
    let mut levels = 0i32;
    let mut physics = true;
    let changed = do_change(scene, frame_id, &mut levels, &mut physics);

    let mut cur = frame_id;
    let mut steps = 0usize;
    while scene.frames[cur].frame_type != FrameType::Model {
        let Some(parent) = scene.frames[cur].parent else {
            break;
        };
        if parent >= scene.frames.len() || steps >= MAX_FRAME_DEPTH {
            break;
        }
        cur = parent;
        steps += 1;
    }
    if scene.frames[cur].frame_type != FrameType::Model {
        return false;
    }

    game.deleted_semaphores.push(cur);
    game.deleted_telephones.push(cur);
    model_collisions_off(scene, colls, cur);

    let full_name = scene.frames[cur].file_name.clone();
    let file_part = match full_name.rfind('\\') {
        Some(idx) => &full_name[idx + 1..],
        None => full_name.as_str(),
    };
    let crash_name = if changed {
        let stem = match file_part.find('.') {
            Some(dot) => &file_part[..dot],
            None => file_part,
        };
        format!("{stem}_c1.i3d")
    } else {
        file_part.to_string()
    };

    let params = CrashActorsParams {
        frame_id: cur,
        pos: impact.pos,
        dir: impact.dir,
        power: impact.power,
        name: &crash_name,
        numbered: changed,
        number: 0,
        levels,
        all_roots: false,
        physics,
    };
    let _ = create_crash_actors(scene, cache, colls, game, &params);
    game.hidden_frames.push(cur);
    scene.frames[cur].on = false;
    scene.debustize_frame(cur);
    true
}

// ============================================================================
// 9-10. HumanLookTo (0x46030) & HumanMoveTo (0x46470)
// ============================================================================

/// Movement command issued by `human_move_to` on a `HumanMovementState`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HumanMoveAction {
    None,
    GoFront(bool),
    GoFrontRight(bool),
    GoRight(bool),
    GoBackRight,
    GoBack,
    GoFrontLeft(bool),
    GoLeft(bool),
    GoBackLeft,
    Breath,
}

/// Actor type of a vehicle the human may occupy.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OccupiedVehicle {
    None,
    Car,
    OtherVehicle,
}

/// Human movement state manipulated by `human_look_to` and `human_move_to` (`C_human`).
#[derive(Debug, Clone, PartialEq)]
pub struct HumanMovementState {
    pub vehicle: OccupiedVehicle,
    pub pos: Vec3,
    pub dir: Vec3,
    pub speed_property: f32,
    pub velocity: Vec3,
    pub last_velocity: Vec3,
    pub velocity_ramp: f32,
    pub next_anim_id: u32,
    pub last_action: HumanMoveAction,
}

impl Default for HumanMovementState {
    fn default() -> Self {
        Self {
            vehicle: OccupiedVehicle::None,
            pos: Vec3::ZERO,
            dir: Vec3::new(0.0, 0.0, 1.0),
            speed_property: 1.0,
            velocity: Vec3::ZERO,
            last_velocity: Vec3::ZERO,
            velocity_ramp: 1.0,
            next_anim_id: 0,
            last_action: HumanMoveAction::None,
        }
    }
}

/// Turns a human horizontally toward `pos` over `time` ms. Returns `true` while still turning.
///
/// Ported from `HumanLookTo` (`game/actors/C_movement.cpp`, VA `0x00446030`).
pub fn human_look_to(
    human: &mut HumanMovementState,
    pos: Vec3,
    time: u32,
    step: bool,
    no_turn: bool,
) -> bool {
    if human.vehicle == OccupiedVehicle::Car {
        return true;
    }
    let mut to = pos.sub(human.pos);
    to.y = 0.0;
    to.normalize();
    let mut dir = human.dir;
    let angle = angle_to_2(Vec2::new(to.x, to.z), Vec2::new(dir.x, dir.z));
    let mut speed = human.speed_property * 0.003;
    if !step {
        speed *= 1.5;
    }
    if angle > 0.0 {
        speed *= -1.0;
    }
    let rot = speed * (time as f32);
    if !rot.is_finite() || !angle.is_finite() {
        return false;
    }
    if rot.abs() > angle.abs() {
        human.dir = to;
        return false;
    }
    if !no_turn && (angle > 2.09 || angle < -2.09) {
        human.next_anim_id = ANIM_TURN1;
        human.velocity_ramp = 0.0;
        human.last_velocity.zero();
        human.velocity.zero();
        return true;
    }
    if step {
        if angle > 0.087 {
            human.next_anim_id = ANIM_RIGHT1;
        }
        if angle < -0.087 {
            human.next_anim_id = ANIM_LEFT1;
        }
        human.velocity_ramp = 0.0;
        human.last_velocity.zero();
    }
    rotate_dir(&mut dir, rot);
    human.dir = dir;
    true
}

/// Options for `human_move_to`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct HumanMoveOptions {
    pub time: u32,
    pub run: bool,
    pub run_limit: u32,
    pub snap: bool,
    pub straight: bool,
}

/// Walks or runs a human toward `pos` for one AI tick. Returns `true` while still moving, `false` on arrival.
///
/// Ported from `HumanMoveTo` (`game/actors/C_movement.cpp`, VA `0x00446470`).
pub fn human_move_to(
    human: &mut HumanMovementState,
    pos: &mut Vec3,
    opts: HumanMoveOptions,
) -> bool {
    if human.vehicle != OccupiedVehicle::None {
        return true;
    }
    if !pos.is_finite() || !human.pos.is_finite() || !human.dir.is_finite() {
        return false;
    }
    let cur = human.pos;
    let mut v = human.dir;
    let d = pos.sub(cur);
    let dist2 = d.x * d.x + d.z * d.z;
    let d2e = dist2 + 0.0001;
    let mut run = opts.run;
    if opts.run_limit > 20 {
        run = false;
    }
    if d2e < 0.001 && d.y.abs() < 2.0 {
        if !opts.snap {
            human.last_action = HumanMoveAction::GoFront(run);
        }
        return false;
    }

    let thr = if opts.snap { 4.0 } else { 0.64 };
    if !opts.straight && d2e < thr && d.y.abs() < 1.5 {
        run = false;
        let mut dir2 = Vec2::new(v.x, v.z);
        let len = (dir2.x * dir2.x + dir2.y * dir2.y).sqrt();
        if len > MRG_ZERO {
            dir2.x = v.x / len;
            dir2.y = v.z / len;
        }
        let dist = dist2.sqrt();
        let to = if dist > MRG_ZERO {
            Vec2::new(d.x / dist, d.z / dist)
        } else {
            Vec2::ZERO
        };
        let angle = angle_to_2(to, dir2);
        let t = opts.time as f32;
        let step = (human.speed_property * 0.003 + 0.0001) * t;
        if (human.speed_property * 1.7 * t) * 0.001 >= dist {
            if opts.snap {
                pos.y = cur.y;
                human.pos = *pos;
            } else if angle > -0.087 && angle < 0.087 {
                human.last_action = HumanMoveAction::GoFront(false);
            }
            human.velocity_ramp = 0.0;
            human.last_velocity.zero();
            return false;
        }
        if angle >= 0.0 {
            if step < angle {
                if (angle - PI / 4.0).abs() < 0.07 {
                    human.last_action = HumanMoveAction::GoFrontRight(false);
                    return true;
                }
                if (angle - PI / 2.0).abs() < 0.07 {
                    human.last_action = HumanMoveAction::GoRight(false);
                    return true;
                }
                if (angle - PI * 3.0 / 4.0).abs() < 0.07 {
                    human.last_action = HumanMoveAction::GoBackRight;
                    return true;
                }
                if (angle - PI).abs() < 0.07 {
                    human.last_action = HumanMoveAction::GoBack;
                    return true;
                }
                let t4 = opts.time.saturating_mul(4);
                if angle < PI / 8.0 {
                    human_look_to(human, *pos, t4, opts.snap, false);
                    return true;
                }
                let delta = if angle < PI * 3.0 / 8.0 {
                    PI / 4.0 - angle
                } else if angle < PI * 5.0 / 8.0 {
                    PI / 2.0 - angle
                } else if angle < PI * 7.0 / 8.0 {
                    PI * 3.0 / 4.0 - angle
                } else {
                    PI - angle
                };
                rotate_dir(&mut v, delta);
                human_look_to(human, cur.add(v), t4, opts.snap, false);
                return true;
            }
        } else if step < -angle {
            if (angle + PI / 4.0).abs() < 0.07 {
                human.last_action = HumanMoveAction::GoFrontLeft(false);
                return true;
            }
            if (angle + PI / 2.0).abs() < 0.07 {
                human.last_action = HumanMoveAction::GoLeft(false);
                return true;
            }
            if (angle + PI * 3.0 / 4.0).abs() < 0.07 {
                human.last_action = HumanMoveAction::GoBackLeft;
                return true;
            }
            if (angle + PI).abs() < 0.07 {
                human.last_action = HumanMoveAction::GoBack;
                return true;
            }
            let t4 = opts.time.saturating_mul(4);
            if -angle < PI / 8.0 {
                human_look_to(human, *pos, t4, opts.snap, false);
                return true;
            }
            let delta = if -angle < PI * 3.0 / 8.0 {
                -(angle + PI / 4.0)
            } else if -angle < PI * 5.0 / 8.0 {
                -(angle + PI / 2.0)
            } else if -angle < PI * 7.0 / 8.0 {
                -(angle + PI * 3.0 / 4.0)
            } else {
                -(angle + PI)
            };
            rotate_dir(&mut v, delta);
            human_look_to(human, cur.add(v), t4, opts.snap, false);
            return true;
        }
    }

    let to = Vec2::new(d.x / d2e, d.z / d2e);
    let dir2 = Vec2::new(v.x, v.z);
    let angle = angle_to_2(to, dir2).abs();
    if angle > 1.3 {
        human.velocity.zero();
        if !human_look_to(
            human,
            *pos,
            opts.time.saturating_mul(2),
            true,
            opts.straight,
        ) {
            human.last_action = HumanMoveAction::Breath;
        }
        return true;
    }

    let dist = d2e.sqrt();
    let turn_denom = human.speed_property * 3.0 + 0.0001;
    let walk_denom = (human.speed_property + 0.0001) * if run { 5.2 } else { 1.9 };
    let turn_time = if turn_denom.abs() > MRG_ZERO {
        angle / turn_denom
    } else {
        f32::INFINITY
    };
    let walk_time = if walk_denom.abs() > MRG_ZERO {
        dist / walk_denom
    } else {
        f32::INFINITY
    };
    if turn_time > walk_time {
        human.velocity_ramp = 0.0;
        human.last_velocity.zero();
        human.velocity.zero();
        human_look_to(human, *pos, opts.time, true, opts.straight);
        return true;
    }

    let speed_mul = if run { 5.0 } else { 1.7 };
    if (opts.time as f32) * 0.001 * speed_mul * human.speed_property > dist {
        if opts.snap {
            human_look_to(human, *pos, opts.time, true, opts.straight);
            pos.y = cur.y;
            human.pos = *pos;
            human.velocity_ramp = 0.0;
            human.last_velocity.zero();
            human.velocity.zero();
            return false;
        }
        human_look_to(human, *pos, opts.time, false, opts.straight);
        human.last_action = HumanMoveAction::GoFront(run);
        return false;
    }

    let dirc = human.dir;
    human.velocity = dirc.scale(speed_mul * human.speed_property);
    human_look_to(human, *pos, opts.time, false, opts.straight);
    human.last_action = HumanMoveAction::GoFront(run);
    true
}

// ============================================================================
// 11. SpreadDir (0x46f20)
// ============================================================================

/// Perturbs `dir` randomly along `spread` and `dir x spread`, then normalizes `dir`.
///
/// Ported from `SpreadDir` (`game/mission/C_Particle.cpp`, VA `0x00446f20`).
pub fn spread_dir(dir: &mut Vec3, spread: Vec3, rng: &mut DeterministicRng) {
    let sq = spread.square();
    if !sq.is_finite() || sq == 0.0 || !dir.is_finite() {
        return;
    }
    let across = dir.cross(spread);
    let r1 = rng.next_unit() * 2.0 - 1.0;
    let r2 = rng.next_unit() * 2.0 - 1.0;
    let delta = spread.scale(r1).add(across.scale(r2));
    *dir = dir.add(delta);
    dir.normalize();
}

// ============================================================================
// 12-14. LoadPatchFile (0x60f20), ReadPatchString (0x61270), UnloadPatchFiles (0x61310)
// ============================================================================

/// Single script patch replacement entry (`C_program::S_prog_change`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProgChange {
    pub mission: Option<Vec<u8>>,
    pub program: Option<Vec<u8>>,
    pub frame: Option<Vec<u8>>,
    pub source: Option<Vec<u8>>,
}

/// Errors encountered while reading a script patch file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PatchError {
    TruncatedHeader,
    InvalidChunkSize,
    UnexpectedChunkType(u16),
    TruncatedPayload,
    LengthLimitExceeded,
    TooManyEntries,
}

/// Reads and XOR-decodes a patch string of `len` bytes using key `(index % 13) + 0x85`.
///
/// Ported from `ReadPatchString` (`game/mission/C_program.cpp`, VA `0x00461270`).
pub fn read_patch_string(
    data: &[u8],
    offset: &mut usize,
    len: usize,
    index: i32,
) -> Result<Vec<u8>, PatchError> {
    if len > MAX_PATCH_STRING_LEN {
        return Err(PatchError::LengthLimitExceeded);
    }
    if *offset > data.len() {
        return Err(PatchError::TruncatedPayload);
    }
    let end = (*offset)
        .checked_add(len)
        .ok_or(PatchError::TruncatedPayload)?;
    let slice = data.get(*offset..end).ok_or(PatchError::TruncatedPayload)?;
    let key = (index.rem_euclid(13) + 0x85) as u8;
    let mut out = Vec::with_capacity(len);
    for &b in slice {
        out.push(b ^ key);
    }
    *offset = end;
    Ok(out)
}

/// Parses a `CT_PROG_CHANGES` (`0x64`) chunk buffer and appends decoded entries atomically.
///
/// Ported from `LoadPatchFile` (`game/mission/C_program.cpp`, VA `0x00460f20`).
pub fn load_patch_file(
    bytes: &[u8],
    change_progs: &mut Vec<ProgChange>,
) -> Result<usize, PatchError> {
    if bytes.len() < 6 {
        return Err(PatchError::TruncatedHeader);
    }
    let chunk_type = u16::from_le_bytes([bytes[0], bytes[1]]);
    let chunk_size = u32::from_le_bytes([bytes[2], bytes[3], bytes[4], bytes[5]]) as usize;
    if chunk_type != CT_PROG_CHANGES {
        return Err(PatchError::UnexpectedChunkType(chunk_type));
    }
    if chunk_size < 6 || chunk_size > bytes.len() {
        return Err(PatchError::InvalidChunkSize);
    }
    let payload = &bytes[6..chunk_size];
    let mut cursor = 0usize;
    let mut staged = Vec::new();
    let mut idx = 0i32;

    while cursor < payload.len() {
        if staged.len() >= MAX_PATCH_ENTRIES {
            return Err(PatchError::TooManyEntries);
        }
        let mission = read_optional_patch_field(payload, &mut cursor, idx)?;
        let program = read_optional_patch_field(payload, &mut cursor, idx)?;
        let frame = read_optional_patch_field(payload, &mut cursor, idx)?;
        let source = read_optional_patch_field(payload, &mut cursor, idx)?;
        staged.push(ProgChange {
            mission,
            program,
            frame,
            source,
        });
        idx = idx.saturating_add(1);
    }

    let added = staged.len();
    change_progs.extend(staged);
    Ok(added)
}

fn read_optional_patch_field(
    payload: &[u8],
    cursor: &mut usize,
    index: i32,
) -> Result<Option<Vec<u8>>, PatchError> {
    if payload.len().saturating_sub(*cursor) < 4 {
        return Err(PatchError::TruncatedPayload);
    }
    let raw_len = i32::from_le_bytes([
        payload[*cursor],
        payload[*cursor + 1],
        payload[*cursor + 2],
        payload[*cursor + 3],
    ]);
    *cursor += 4;
    if raw_len < 0 {
        return Err(PatchError::LengthLimitExceeded);
    }
    let len = raw_len as usize;
    if len == 0 {
        return Ok(None);
    }
    read_patch_string(payload, cursor, len, index).map(Some)
}

/// Frees and clears all loaded script patch entries (in reverse order, matching C++).
///
/// Ported from `UnloadPatchFiles` (`game/mission/C_program.cpp`, VA `0x00461310`).
pub fn unload_patch_files(change_progs: &mut Vec<ProgChange>) -> usize {
    let count = change_progs.len();
    while change_progs.pop().is_some() {}
    count
}

// ============================================================================
// 15-16, 26, 28-30. Math Template & Vector Helpers
//   Max(float) (0x7c290), Max(int) (0x7c2b0), operator*(float, S_vector) (0xf8430),
//   GetBoundPoints2D (0xf86e0), UpCross (0x11ac80), CrossUp (0x11acd0), Min(uint) (0x130320)
// ============================================================================

/// Returns the larger of two floats (`a > b ? a : b`).
///
/// Ported from `Max(float const &, float const &)` (`game/mission/C_program.h`, VA `0x0047c290`).
pub fn max_f32(a: f32, b: f32) -> f32 {
    if a > b {
        a
    } else {
        b
    }
}

/// Returns the larger of two signed 32-bit integers (`a > b ? a : b`).
///
/// Ported from `Max(int const &, int const &)` (`game/mission/C_program.h`, VA `0x0047c2b0`).
pub fn max_i32(a: i32, b: i32) -> i32 {
    if a > b {
        a
    } else {
        b
    }
}

/// Scales a 3D vector by a scalar (`operator*(float, S_vector)`).
///
/// Ported from `operator*` (`game/ai/jp_ai_checkbuild.cpp` / `I3d_math.h`, VA `0x004f8430`).
pub fn scalar_mul_vec3(f: f32, v: Vec3) -> Vec3 {
    Vec3::new(v.x * f, v.y * f, v.z * f)
}

/// Appends the 4 ground-plane (XZ) bounding corners of `frame`, expanded by `0.7`, into `points`.
///
/// Ported from `GetBoundPoints2D` (`game/ai/jp_ai_checkpoints.cpp`, VA `0x004f86e0`).
pub fn get_bound_points_2d(points: &mut Vec<Vec2>, frame: Option<&SceneFrame>) -> bool {
    let Some(frm) = frame else {
        return false;
    };
    let bb = frm.hr_bbox;
    let m = frm.world_matrix;
    let y = (bb.max.y + bb.min.y) * 0.5;
    let corners = [
        Vec3::new(bb.min.x - 0.7, y, bb.min.z - 0.7),
        Vec3::new(bb.max.x + 0.7, y, bb.min.z - 0.7),
        Vec3::new(bb.max.x + 0.7, y, bb.max.z + 0.7),
        Vec3::new(bb.min.x - 0.7, y, bb.max.z + 0.7),
    ];
    for c in corners {
        let world = c.transform_point(&m);
        points.push(Vec2::new(world.x, world.z));
    }
    true
}

/// Computes `world_up x v` where `world_up = (0, 1, 0)`.
///
/// Ported from `UpCross` (`game/ai/jp_ai_entity.cpp`, VA `0x0051ac80`).
pub fn up_cross(v: Vec3) -> Vec3 {
    Vec3::new(0.0, 1.0, 0.0).cross(v)
}

/// Computes `v x world_up` where `world_up = (0, 1, 0)`.
///
/// Ported from `CrossUp` (`game/ai/jp_ai_entity.cpp`, VA `0x0051acd0`).
pub fn cross_up(v: Vec3) -> Vec3 {
    v.cross(Vec3::new(0.0, 1.0, 0.0))
}

/// Returns the smaller of two unsigned 32-bit integers (`a < b ? a : b`).
///
/// Ported from `Min(unsigned int const &, unsigned int const &)` (`game/ai/jp_ai_entity.h`, VA `0x00530320`).
pub fn min_u32(a: u32, b: u32) -> u32 {
    if a < b {
        a
    } else {
        b
    }
}

// ============================================================================
// 17. cbEnumLights (0x947d0)
// ============================================================================

/// Railway projector light instance created by `cb_enum_lights` (`S_rail_light`).
#[derive(Debug, Clone, PartialEq)]
pub struct RailLight {
    pub pos: Vec3,
    pub rot: Quat,
    pub projector_frame_id: usize,
    pub parent_frame_id: usize,
}

/// Context passed to `cb_enum_lights` (`S_enum_lights`).
#[derive(Debug, Clone)]
pub struct EnumLightsContext {
    pub parent_frame_id: usize,
    pub night_mission: bool,
    pub game_effects: u32,
    pub allow_projector_create: bool,
    pub allow_texture_load: bool,
    pub tram_lights: Vec<RailLight>,
}

/// Toggles railway light frames by day/night and creates night-time `RAIL_PROJECTOR` visuals.
///
/// Ported from `cbEnumLights` (`game/vehicles/C_railway.cpp`, VA `0x004947d0`).
pub fn cb_enum_lights(
    scene: &mut SceneGraph,
    frame_id: usize,
    ctx: &mut EnumLightsContext,
) -> EnumRet {
    let Some(frm_snapshot) = scene.frames.get(frame_id).cloned() else {
        return EnumRet::Ok;
    };
    let prop = frm_snapshot.property.as_str();

    if prop.eq_ignore_ascii_case("RAIL_LIGHT_ON") {
        scene.frames[frame_id].on = ctx.night_mission;
    }
    if prop.eq_ignore_ascii_case("RAIL_LIGHT_OFF") {
        scene.frames[frame_id].on = !ctx.night_mission;
    }
    if prop.eq_ignore_ascii_case("RAIL_PROJECTOR") {
        if ctx.night_mission && ctx.game_effects > OPTION_MEDIUM {
            if !ctx.allow_projector_create {
                return EnumRet::Ok;
            }
            let (parent_matrix, parent_parent) = match scene.frames.get(ctx.parent_frame_id) {
                Some(pf) => (pf.world_matrix, pf.parent),
                None => (Mat4::IDENTITY, None),
            };
            let world_pos = frm_snapshot.pos.transform_point(&parent_matrix);
            let mut q = frm_snapshot.rot;
            q.rotate_by_matrix(&parent_matrix);

            let proj_id = scene.add_frame(SceneFrame {
                name: "rail_projector".to_string(),
                frame_type: FrameType::Visual,
                visual_type: VisualType::Projector,
                pos: world_pos,
                rot: q,
                scale: Vec3::new(4.0, 10.0, 9.0),
                projector_color: Vec3::new(1.0, 1.0, 1.0),
                projector_mode: PROJECTOR_MODE_ADD_FADE,
                projector_texture: if ctx.allow_texture_load {
                    Some("railprojector.bmp".to_string())
                } else {
                    None
                },
                projector_orthogonal: true,
                on: true,
                updated: true,
                ..SceneFrame::default()
            });
            scene.link_child(proj_id, parent_parent);

            ctx.tram_lights.push(RailLight {
                pos: frm_snapshot.pos,
                rot: frm_snapshot.rot,
                projector_frame_id: proj_id,
                parent_frame_id: ctx.parent_frame_id,
            });
        } else {
            scene.frames[frame_id].on = false;
        }
    }
    EnumRet::Ok
}

// ============================================================================
// 18. CbEnumDeform (0xd1a80)
// ============================================================================

/// Deform zone category (`DEFZONE_*` in `C_Vehicle.h`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u16)]
pub enum DeformZoneType {
    Body = 1,
    Bumper = 2,
    Glass = 3,
    Mirror = 4,
    Light = 5,
    Wing = 6,
    Spz = 7,
    Door = 8,
    Roof = 9,
}

/// Deform zone record (`S_DEFORM_ZONE`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeformZone {
    pub frame_id: usize,
    pub zone_type: DeformZoneType,
    pub mesh_id: usize,
}

/// Mesh storage supporting mesh duplication for deform zones.
#[derive(Debug, Clone, Default)]
pub struct MeshStore {
    pub meshes: Vec<Vec<Vec3>>,
    pub fail_create: bool,
    pub fail_duplicate: bool,
}

impl MeshStore {
    pub fn add_mesh(&mut self, vertices: Vec<Vec3>) -> usize {
        let id = self.meshes.len();
        self.meshes.push(vertices);
        id
    }
}

/// Builds a deform zone with a duplicated mesh for frames with `[DEFORM ...]` properties.
///
/// Ported from `CbEnumDeform` (`game/vehicles/C_Vehicle.cpp`, VA `0x004d1a80`).
pub fn cb_enum_deform(
    frame: &mut SceneFrame,
    meshes: &mut MeshStore,
    zones: &mut Vec<DeformZone>,
) -> EnumRet {
    let bytes = frame.property.as_bytes();
    let len = bytes.len();
    if len <= 11 {
        return EnumRet::Ok;
    }
    let mut i = 0;
    while i < len && bytes[i] != b'[' {
        i += 1;
    }
    if i >= len {
        return EnumRet::Ok;
    }
    i += 1;
    let start = i;
    while i < len && bytes[i] != b']' {
        i += 1;
    }
    if i >= len {
        return EnumRet::Ok;
    }
    let n = i - start;
    if n < 10 {
        return EnumRet::Ok;
    }
    let inner = &bytes[start..i];
    let zone_type = if n >= 11 && inner.starts_with(b"DEFORM BODY") {
        DeformZoneType::Body
    } else if n >= 13 && inner.starts_with(b"DEFORM BUMPER") {
        DeformZoneType::Bumper
    } else if n >= 12 && inner.starts_with(b"DEFORM GLASS") {
        DeformZoneType::Glass
    } else if n >= 12 && inner.starts_with(b"DEFORM LIGHT") {
        DeformZoneType::Light
    } else if inner.starts_with(b"DEFORM SPZ") {
        DeformZoneType::Spz
    } else if n >= 13 && inner.starts_with(b"DEFORM MIRROR") {
        DeformZoneType::Mirror
    } else if n >= 11 && inner.starts_with(b"DEFORM WING") {
        DeformZoneType::Wing
    } else if n >= 11 && inner.starts_with(b"DEFORM DOOR") {
        DeformZoneType::Door
    } else if n >= 11 && inner.starts_with(b"DEFORM ROOF") {
        DeformZoneType::Roof
    } else {
        return EnumRet::Ok;
    };

    if meshes.fail_create {
        return EnumRet::Cancel;
    }
    let Some(src_mesh_id) = frame.mesh_id else {
        return EnumRet::Cancel;
    };
    if meshes.fail_duplicate || src_mesh_id >= meshes.meshes.len() {
        return EnumRet::Cancel;
    }
    let cloned = meshes.meshes[src_mesh_id].clone();
    let new_mesh_id = meshes.add_mesh(cloned);
    frame.mesh_id = Some(new_mesh_id);
    zones.push(DeformZone {
        frame_id: frame.id,
        zone_type,
        mesh_id: new_mesh_id,
    });
    EnumRet::Ok
}

// ============================================================================
// 19. WideToChar (0xf1a30)
// ============================================================================

/// Converts a UTF-16 wide string into a NUL-terminated single-byte ACP buffer of at most `size` chars.
///
/// Ported from `WideToChar` (`game/input/controls.cpp`, VA `0x004f1a30`).
pub fn wide_to_char(src: &[u16], size: usize) -> Vec<u8> {
    let wlen = src.iter().position(|&c| c == 0).unwrap_or(src.len());
    let limit = wlen.min(size);
    let mut out = Vec::with_capacity(limit.saturating_add(1));
    for decoded in std::char::decode_utf16(src[..wlen].iter().copied()) {
        if out.len() >= limit {
            break;
        }
        let byte = match decoded {
            Ok(ch) => unicode_to_acp_byte(ch),
            Err(_) => b'?',
        };
        out.push(byte);
    }
    out.push(0);
    out
}

fn unicode_to_acp_byte(ch: char) -> u8 {
    let cp = ch as u32;
    if cp <= 0x7f {
        return cp as u8;
    }
    // Common Windows-1252 / Windows-1250 Latin-1 & Czech key-name mappings.
    match ch {
        '\u{00A0}'..='\u{00FF}' => cp as u8,
        '\u{010C}' => 0xC8, // C caron
        '\u{010D}' => 0xE8, // c caron
        '\u{010E}' => 0xCF, // D caron
        '\u{010F}' => 0xEF, // d caron
        '\u{011A}' => 0xCC, // E caron
        '\u{011B}' => 0xEC, // e caron
        '\u{0147}' => 0xD2, // N caron
        '\u{0148}' => 0xF2, // n caron
        '\u{0158}' => 0xD8, // R caron
        '\u{0159}' => 0xF8, // r caron
        '\u{0160}' => 0x8A, // S caron
        '\u{0161}' => 0x9A, // s caron
        '\u{0164}' => 0x8D, // T caron
        '\u{0165}' => 0x9D, // t caron
        '\u{016E}' => 0xD9, // U ring
        '\u{016F}' => 0xF9, // u ring
        '\u{017D}' => 0x8E, // Z caron
        '\u{017E}' => 0x9E, // z caron
        _ => b'?',
    }
}

// ============================================================================
// 20-25. Console System: ConsoleReg (0xf6590), ConsoleUnReg (0xf67a0),
//        ConsoleRender (0xf6850), CreateFontTexture (0xf6920),
//        ConsolesInit (0xf6980), ConsolesDone (0xf6990)
// ============================================================================

/// Font glyph UV rectangle and advance width (`S_font_char`, 20 bytes in `fnt_matrix.bin`).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct FontChar {
    pub left: f32,
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
    pub width: f32,
}

/// Transformed-lit screen vertex emitted by console rendering (`TLVERTEX`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TlVertex {
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub rhw: f32,
    pub color: u32,
    pub u: f32,
    pub v: f32,
}

/// Single line inside a `ConsoleInstance` (`S_console_line`).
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

/// Text console instance (`C_console`).
#[derive(Debug, Clone)]
pub struct ConsoleInstance {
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

impl Default for ConsoleInstance {
    fn default() -> Self {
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
}

impl ConsoleInstance {
    pub fn clear(&mut self) {
        self.text_lines.clear();
        self.elapsed = 0;
    }

    fn render_into(
        &self,
        scrn_sx: f32,
        scrn_sy: f32,
        fnt_table: &[FontChar; 256],
        verts: &mut Vec<TlVertex>,
        draw_batches: &mut Vec<usize>,
    ) {
        let base_x = (scrn_sx * self.x) as i32;
        let mut line_y = self.y;
        if self.upwards {
            line_y -= self.sy;
        }
        let line_count = self.text_lines.len();
        let indices: Vec<usize> = if self.reversed {
            (0..line_count).rev().collect()
        } else {
            (0..line_count).collect()
        };

        for idx in indices {
            if !(line_y > 0.0 && line_y < 1.0) {
                continue;
            }
            let line = &self.text_lines[idx];
            let bytes = line.text.as_bytes();
            let size = scrn_sy * self.sx;
            let r = (if line.r == -1 { self.r } else { line.r } & 0xff) as u32;
            let g = (if line.g == -1 { self.g } else { line.g } & 0xff) as u32;
            let b = (if line.b == -1 { self.b } else { line.b } & 0xff) as u32;
            let color = 0xff00_0000 | (r << 16) | (g << 8) | b;

            if verts.len().saturating_add(bytes.len().saturating_mul(6)) > CONSOLE_MAX_VERTS
                && !verts.is_empty()
            {
                draw_batches.push(verts.len() / 3);
                verts.clear();
            }

            let mut cx = base_x;
            let mut cy = line_y * scrn_sy;
            let mut advance = true;
            if line.x > 0.0 {
                advance = false;
                cx = (scrn_sx * line.x) as i32;
                cy = scrn_sy * line.y;
            }

            let char_iter: Vec<u8> = if self.right_aligned {
                bytes.iter().copied().rev().collect()
            } else {
                bytes.to_vec()
            };
            for c in char_iter {
                let glyph = fnt_table[c as usize];
                let scaled_w = size * glyph.width;
                if !scaled_w.is_finite() || scaled_w == 0.0 {
                    let gap = (size * 0.4) as i32;
                    if self.right_aligned {
                        cx = cx.saturating_sub(gap);
                    } else {
                        cx = cx.saturating_add(gap);
                    }
                } else {
                    let w = scaled_w as i32;
                    if self.right_aligned {
                        cx = cx.saturating_sub(w);
                    }
                    if verts.len() + 6 > CONSOLE_MAX_VERTS && !verts.is_empty() {
                        draw_batches.push(verts.len() / 3);
                        verts.clear();
                    }
                    let x0 = cx as f32;
                    let x1 = cx.saturating_add(w) as f32;
                    let y0 = cy;
                    let y1 = cy + size;
                    verts.push(TlVertex {
                        x: x0,
                        y: y0,
                        z: 0.0,
                        rhw: 1.0,
                        color,
                        u: glyph.left,
                        v: glyph.top,
                    });
                    verts.push(TlVertex {
                        x: x1,
                        y: y1,
                        z: 0.0,
                        rhw: 1.0,
                        color,
                        u: glyph.right,
                        v: glyph.bottom,
                    });
                    verts.push(TlVertex {
                        x: x0,
                        y: y1,
                        z: 0.0,
                        rhw: 1.0,
                        color,
                        u: glyph.left,
                        v: glyph.bottom,
                    });
                    verts.push(TlVertex {
                        x: x0,
                        y: y0,
                        z: 0.0,
                        rhw: 1.0,
                        color,
                        u: glyph.left,
                        v: glyph.top,
                    });
                    verts.push(TlVertex {
                        x: x1,
                        y: y0,
                        z: 0.0,
                        rhw: 1.0,
                        color,
                        u: glyph.right,
                        v: glyph.top,
                    });
                    verts.push(TlVertex {
                        x: x1,
                        y: y1,
                        z: 0.0,
                        rhw: 1.0,
                        color,
                        u: glyph.right,
                        v: glyph.bottom,
                    });
                    if !self.right_aligned {
                        cx = cx.saturating_add(w);
                    }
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
        if !verts.is_empty() {
            draw_batches.push(verts.len() / 3);
            verts.clear();
        }
    }
}

/// Registration entry in `_consoles` (`S_con_register`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConsoleRegistration {
    pub console_id: usize,
    pub flags: u32,
    pub count: i32,
}

/// Asset/render environment for the console subsystem.
#[derive(Debug, Clone)]
pub struct ConsoleSubsystem {
    pub consoles: Vec<ConsoleInstance>,
    pub registered: Vec<ConsoleRegistration>,
    pub is_on: i32,
    pub fonty: Option<u32>,
    pub fonty_released_count: u32,
    pub next_texture_id: u32,
    pub fnt_table: [FontChar; 256],
    pub use_zb: bool,
    pub alpha_state: u32,
    pub bound_texture: Option<u32>,
    pub scrn_sx: f32,
    pub scrn_sy: f32,
    pub draw_batches: Vec<usize>,
    pub allow_font_texture: bool,
    pub fnt_matrix_bytes: Option<Vec<u8>>,
}

impl Default for ConsoleSubsystem {
    fn default() -> Self {
        Self {
            consoles: Vec::new(),
            registered: Vec::new(),
            is_on: 1,
            fonty: None,
            fonty_released_count: 0,
            next_texture_id: 1,
            fnt_table: [FontChar::default(); 256],
            use_zb: true,
            alpha_state: 0,
            bound_texture: None,
            scrn_sx: 800.0,
            scrn_sy: 600.0,
            draw_batches: Vec::new(),
            allow_font_texture: true,
            fnt_matrix_bytes: None,
        }
    }
}

impl ConsoleSubsystem {
    pub fn add_console(&mut self, console: ConsoleInstance) -> usize {
        let id = self.consoles.len();
        self.consoles.push(console);
        id
    }
}

/// Registers a console handle with `flags`, incrementing its reference count if already registered.
///
/// Ported from `ConsoleReg` (`game/ui/console.cpp`, VA `0x004f6590`).
pub fn console_reg(sys: &mut ConsoleSubsystem, console_id: usize, flags: u32) {
    for reg in sys.registered.iter_mut().rev() {
        if reg.console_id == console_id {
            reg.count = reg.count.saturating_add(1);
            return;
        }
    }
    sys.registered.push(ConsoleRegistration {
        console_id,
        flags,
        count: 1,
    });
}

/// Unregisters a console handle, clearing and removing it when its count reaches zero.
///
/// Ported from `ConsoleUnReg` (`game/ui/console.cpp`, VA `0x004f67a0`).
pub fn console_unreg(sys: &mut ConsoleSubsystem, console_id: usize) {
    for idx in (0..sys.registered.len()).rev() {
        if sys.registered[idx].console_id == console_id {
            sys.registered[idx].count = sys.registered[idx].count.saturating_sub(1);
            if sys.registered[idx].count == 0 {
                if let Some(c) = sys.consoles.get_mut(console_id) {
                    c.clear();
                }
                sys.registered.remove(idx);
            }
            break;
        }
    }
}

/// Renders all eligible registered consoles using the font texture and restores the Z-buffer state.
///
/// Ported from `ConsoleRender` (`game/ui/console.cpp`, VA `0x004f6850`).
pub fn console_render(sys: &mut ConsoleSubsystem) -> usize {
    let Some(tex) = sys.fonty else {
        return 0;
    };
    let saved_zb = sys.use_zb;
    sys.use_zb = false;
    sys.alpha_state = ALPHASTATE_TEST;
    sys.bound_texture = Some(tex);

    let mut verts = Vec::new();
    let mut rendered = 0usize;
    for idx in (0..sys.registered.len()).rev() {
        let reg = sys.registered[idx].clone();
        if sys.is_on != 0 || (reg.flags & CONREG_RENDER) != 0 {
            if let Some(console) = sys.consoles.get(reg.console_id) {
                console.render_into(
                    sys.scrn_sx,
                    sys.scrn_sy,
                    &sys.fnt_table,
                    &mut verts,
                    &mut sys.draw_batches,
                );
                rendered += 1;
            }
        }
        if (reg.flags & CONREG_CLEAR) != 0 {
            if let Some(console) = sys.consoles.get_mut(reg.console_id) {
                console.clear();
            }
        }
    }
    sys.use_zb = saved_zb;
    rendered
}

/// Creates the console font texture (`editfont.bmp`) and loads `fnt_matrix.bin` into `fnt_table`.
///
/// Ported from `CreateFontTexture` (`game/ui/console.cpp`, VA `0x004f6920`).
pub fn create_font_texture(sys: &mut ConsoleSubsystem, out_texture: &mut Option<u32>) -> bool {
    *out_texture = None;
    if !sys.allow_font_texture {
        return false;
    }
    let tex_id = sys.next_texture_id;
    sys.next_texture_id = sys.next_texture_id.saturating_add(1);
    *out_texture = Some(tex_id);

    sys.fnt_table = [FontChar::default(); 256];
    let Some(matrix_bytes) = sys.fnt_matrix_bytes.as_deref() else {
        return true;
    };
    let entry_count = (matrix_bytes.len() / 20).min(256);
    for (i, slot) in sys.fnt_table.iter_mut().take(entry_count).enumerate() {
        let base = i * 20;
        let read_f32 = |off: usize| -> f32 {
            let v = f32::from_le_bytes([
                matrix_bytes[base + off],
                matrix_bytes[base + off + 1],
                matrix_bytes[base + off + 2],
                matrix_bytes[base + off + 3],
            ]);
            if v.is_finite() {
                v
            } else {
                0.0
            }
        };
        *slot = FontChar {
            left: read_f32(0),
            top: read_f32(4),
            right: read_f32(8),
            bottom: read_f32(12),
            width: read_f32(16),
        };
    }
    true
}

/// Initializes the console subsystem's shared font texture (`fonty`).
///
/// Ported from `ConsolesInit` (`game/ui/console.cpp`, VA `0x004f6980`).
pub fn consoles_init(sys: &mut ConsoleSubsystem) -> bool {
    let mut tex = None;
    let ok = create_font_texture(sys, &mut tex);
    sys.fonty = tex;
    ok
}

/// Releases the console font texture without clearing the handle, matching `ConsolesDone`.
///
/// Ported from `ConsolesDone` (`game/ui/console.cpp`, VA `0x004f6990`).
pub fn consoles_done(sys: &mut ConsoleSubsystem) {
    if sys.fonty.is_some() {
        sys.fonty_released_count = sys.fonty_released_count.saturating_add(1);
    }
}

// ============================================================================
// 31-39. Racing Loop, Podium Cutscene & Menu Flow (game/ui/multiloop.cpp)
//   OpenMenuScene (0x149140), PlayMovie (0x149170), StartPodiumCutscene (0x1491e0),
//   EndPodiumCutscene (0x149300), GameLoopSingle1 (0x1493d0), RunRacing (0x149920),
//   ExecuteRacingMenu (0x149b80), RacingMisse06 (0x149d00), RacingMisse06ExecuteLoop (0x149e20)
// ============================================================================

/// Menu returned by `run_racing` and executed by `execute_racing_menu`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RacingMenuKind {
    RacingMain,
    Championship(i32),
    SingleRace(bool),
    GameMenuRacing,
}

/// Human racer state tracked inside `RacingState`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct RacingOpponent {
    pub name: String,
    pub car_id: u32,
    pub place_id: u32,
    pub finished: bool,
    pub dead: bool,
    pub recover_count: u32,
}

/// Circuit descriptor tracked inside `RacingState`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RacingCircuit {
    pub mission_name: String,
}

/// Racing subsystem state (`C_racing` / global `CRacing`).
#[derive(Debug, Clone)]
pub struct RacingState {
    pub circuits: Vec<RacingCircuit>,
    pub current_circuit_idx: usize,
    pub is_last_champ_circuit: bool,
    pub champ_lock_state: u32,
    pub championship_pos: u32,
    pub mission_race: bool,
    pub repeat_race: bool,
    pub mirror: bool,
    pub replay: bool,
    pub damage: bool,
    pub damage_asked: bool,
    pub difficulty: u32,
    pub race_type: i32,
    pub race_mode: i32,
    pub laps: i32,
    pub saved_laps: i32,
    pub rcam_timer: u32,
    pub human_opponent: RacingOpponent,
    pub opponents: Vec<RacingOpponent>,
    pub race_ended: bool,
    pub final_positions_faked: bool,
    pub podium_created: bool,
    pub podium_deleted: bool,
    pub timer_started_count: u32,
    pub elapsed_time_added_count: u32,
}

impl Default for RacingState {
    fn default() -> Self {
        Self {
            circuits: vec![RacingCircuit {
                mission_name: "mise06-autodrom".to_string(),
            }],
            current_circuit_idx: 0,
            is_last_champ_circuit: false,
            champ_lock_state: 1,
            championship_pos: 1,
            mission_race: false,
            repeat_race: false,
            mirror: false,
            replay: false,
            damage: false,
            damage_asked: false,
            difficulty: 1,
            race_type: RACE_TYPE_SINGLE,
            race_mode: RACE_MODE_RACE,
            laps: 3,
            saved_laps: 3,
            rcam_timer: 0,
            human_opponent: RacingOpponent::default(),
            opponents: Vec::new(),
            race_ended: false,
            final_positions_faked: false,
            podium_created: false,
            podium_deleted: false,
            timer_started_count: 0,
            elapsed_time_added_count: 0,
        }
    }
}

impl RacingState {
    pub fn current_mission_name(&self) -> &str {
        self.circuits
            .get(self.current_circuit_idx)
            .map(|c| c.mission_name.as_str())
            .unwrap_or("")
    }

    pub fn generate_opponents(&mut self, count: u32) {
        let clamped = (count as usize).min(MAX_RACE_OPPONENTS);
        self.opponents.clear();
        for i in 0..clamped {
            self.opponents.push(RacingOpponent {
                name: format!("Opponent {}", i + 1),
                car_id: (i as u32) + 1,
                place_id: 0,
                finished: false,
                dead: false,
                recover_count: 0,
            });
        }
    }
}

/// Scripted per-frame event for driving `game_loop_single_1` deterministically.
#[derive(Debug, Clone)]
pub struct LoopFrameInput {
    pub dt_ms: i32,
    pub key: u8,
    pub cheat_key: u8,
    pub replace_car_pressed: bool,
    pub finish_human: bool,
    pub human_place_override: Option<u32>,
    pub stop_cutscene: bool,
    pub game_failed: bool,
    pub deinit_after_tick: bool,
}

impl Default for LoopFrameInput {
    fn default() -> Self {
        Self {
            dt_ms: 16,
            key: 0,
            cheat_key: 0,
            replace_car_pressed: false,
            finish_human: false,
            human_place_override: None,
            stop_cutscene: false,
            game_failed: false,
            deinit_after_tick: false,
        }
    }
}

/// Complete runtime environment for the `multiloop.cpp` functions.
#[derive(Debug, Clone)]
pub struct RacingLoopRuntime {
    pub racing: Option<RacingState>,
    pub game_initialized: bool,
    pub game_failed: bool,
    pub fail_mission_open: bool,
    pub has_player: bool,
    pub player_idle_anims: bool,
    pub skip_frames: i32,
    pub record_playing: bool,
    pub cutscene_playing: bool,
    pub cutscene_file: Option<String>,
    pub camera_locked: bool,
    pub camera_lock_axes: Option<(Vec3, Vec3)>,
    pub indicator_flags: u32,
    pub indicator_flag_stack: Vec<u32>,
    pub widescreen_on: bool,
    pub widescreen_ratio: f32,
    pub widescreen_fade_ms: u32,
    pub base_cache_open: bool,
    pub silver_screen_active: bool,
    pub present_enabled: bool,
    pub replay_record: bool,
    pub replay_play: bool,
    pub replay_load_succeeds: bool,
    pub fpu_control: u16,
    pub mission_number: i32,
    pub mission_number_kept: bool,
    pub control_values: Vec<f32>,
    pub control_pressed: Vec<f32>,
    pub active_cheat_key: u8,
    pub frame_inputs: VecDeque<LoopFrameInput>,
    pub menu_choices: VecDeque<u32>,
    pub max_loop_steps: usize,
    pub events: Vec<String>,
}

impl Default for RacingLoopRuntime {
    fn default() -> Self {
        Self {
            racing: None,
            game_initialized: false,
            game_failed: false,
            fail_mission_open: false,
            has_player: true,
            player_idle_anims: true,
            skip_frames: 0,
            record_playing: false,
            cutscene_playing: false,
            cutscene_file: None,
            camera_locked: false,
            camera_lock_axes: None,
            indicator_flags: 0,
            indicator_flag_stack: Vec::new(),
            widescreen_on: false,
            widescreen_ratio: 0.0,
            widescreen_fade_ms: 0,
            base_cache_open: false,
            silver_screen_active: false,
            present_enabled: true,
            replay_record: false,
            replay_play: false,
            replay_load_succeeds: true,
            fpu_control: 0,
            mission_number: 0,
            mission_number_kept: false,
            control_values: vec![0.0; 32],
            control_pressed: vec![0.0; 32],
            active_cheat_key: 0,
            frame_inputs: VecDeque::new(),
            menu_choices: VecDeque::new(),
            max_loop_steps: DEFAULT_MAX_LOOP_STEPS,
            events: Vec::new(),
        }
    }
}

impl RacingLoopRuntime {
    fn open_mission(&mut self, name: &str) -> bool {
        self.events.push(format!("mission_open:{name}"));
        !self.fail_mission_open
    }

    fn game_init(&mut self) {
        self.game_initialized = true;
        self.events.push("game_init".to_string());
    }

    fn game_done(&mut self) {
        self.game_initialized = false;
        self.events.push("game_done".to_string());
    }

    fn set_replay(&mut self, record: bool, play: bool) {
        self.replay_record = record;
        self.replay_play = play;
        self.events.push(format!("replay_set:{record}:{play}"));
    }

    fn execute_menu(&mut self, kind: RacingMenuKind) -> u32 {
        self.events.push(format!("menu_exec:{kind:?}"));
        self.menu_choices
            .pop_front()
            .unwrap_or(RACEMENU_RESULT_EXIT)
    }
}

/// Opens the `"00menu"` mission scene and initializes the game for the racing menus.
///
/// Ported from `OpenMenuScene` (`game/ui/multiloop.cpp`, VA `0x00549140`).
pub fn open_menu_scene(rt: &mut RacingLoopRuntime) {
    let _ = rt.open_mission("00menu");
    rt.game_init();
}

/// Plays the `"fmvchamp"` championship victory mission while temporarily hiding `CRacing`.
///
/// Ported from `PlayMovie` (`game/ui/multiloop.cpp`, VA `0x00549170`).
pub fn play_movie(rt: &mut RacingLoopRuntime) {
    rt.game_done();
    rt.events.push("mission_close".to_string());
    let _ = rt.open_mission("fmvchamp");
    rt.events
        .push("load_collision:missions\\fmvchamp\\tree.klz".to_string());
    let saved_racing = rt.racing.take();
    rt.game_init();
    game_loop_single_1(rt);
    rt.racing = saved_racing;
}

/// Starts the post-race podium cutscene, locking the camera and loading the race diff & replay.
///
/// Ported from `StartPodiumCutscene` (`game/ui/multiloop.cpp`, VA `0x005491e0`).
pub fn start_podium_cutscene(rt: &mut RacingLoopRuntime) {
    let mission_name = rt
        .racing
        .as_ref()
        .map(|r| r.current_mission_name().to_string())
        .unwrap_or_default();
    let diff_file = if mission_name == "mise06-autodrom" {
        "difrace6.chg"
    } else {
        "difrace.chg"
    };
    rt.events.push(format!("load_diff:{diff_file}"));
    rt.camera_locked = true;
    rt.camera_lock_axes = Some((Vec3::new(1.0, 0.0, 0.0), Vec3::new(0.0, 1.0, 0.0)));
    rt.indicator_flag_stack.push(rt.indicator_flags);
    rt.indicator_flags = INDF_WIDESCREEN;
    rt.cutscene_file = Some("records\\recordrace.rep".to_string());
    rt.cutscene_playing = true;
    rt.widescreen_ratio = 1.0 / 1.85;
    rt.widescreen_on = true;
    rt.widescreen_fade_ms = 250;
    if rt.has_player {
        rt.player_idle_anims = false;
    }
    if rt.skip_frames < 1 {
        rt.skip_frames = 1;
    }
    rt.record_playing = true;
}

/// Ends the post-race podium cutscene and restores camera, HUD flags, player idle anims, and sound arena.
///
/// Ported from `EndPodiumCutscene` (`game/ui/multiloop.cpp`, VA `0x00549300`).
pub fn end_podium_cutscene(rt: &mut RacingLoopRuntime) {
    rt.events.push("clear_diff_data".to_string());
    rt.events.push("destroy_cutscene_particles".to_string());
    rt.cutscene_playing = false;
    rt.cutscene_file = None;
    rt.camera_locked = false;
    rt.camera_lock_axes = None;
    if let Some(prev) = rt.indicator_flag_stack.pop() {
        rt.indicator_flags = prev;
    }
    rt.widescreen_on = false;
    rt.widescreen_fade_ms = 250;
    if rt.has_player {
        rt.player_idle_anims = true;
    }
    if rt.skip_frames < 2 {
        rt.skip_frames = 2;
    }
    rt.events.push("sound_arena_init".to_string());
    rt.record_playing = false;
}

/// Runs the racing/cutscene single-player frame loop until finished, exited, or deinitialized.
///
/// Ported from `GameLoopSingle1` (`game/ui/multiloop.cpp`, VA `0x005493d0`).
pub fn game_loop_single_1(rt: &mut RacingLoopRuntime) {
    rt.events.push("null_timer".to_string());
    let mut podium = false;
    let mut frames: u32 = 0;
    let mut steps: usize = 0;

    while rt.game_initialized && steps < rt.max_loop_steps {
        steps += 1;
        let input = rt.frame_inputs.pop_front().unwrap_or_default();
        let time = input.dt_ms.clamp(1, 83) as u32;
        let mut key = input.key;

        if input.replace_car_pressed && CTRL_REPLACE_CAR < rt.control_values.len() {
            rt.control_values[CTRL_REPLACE_CAR] = 1.0;
        } else if CTRL_REPLACE_CAR < rt.control_values.len() {
            rt.control_values[CTRL_REPLACE_CAR] = 0.0;
        }

        if input.cheat_key != 0 && input.cheat_key == rt.active_cheat_key {
            key = 0;
            rt.control_values.fill(0.0);
            rt.control_pressed.fill(0.0);
            rt.events.push("cheat_consumed".to_string());
        }

        let replace_car = rt
            .control_values
            .get(CTRL_REPLACE_CAR)
            .copied()
            .unwrap_or(0.0)
            != 0.0;
        if replace_car {
            if let Some(racing) = rt.racing.as_mut() {
                racing.human_opponent.recover_count =
                    racing.human_opponent.recover_count.saturating_add(1);
            }
        }

        if input.finish_human {
            if let Some(racing) = rt.racing.as_mut() {
                racing.human_opponent.finished = true;
                if let Some(place) = input.human_place_override {
                    racing.human_opponent.place_id = place;
                }
            }
        }
        if input.stop_cutscene {
            rt.cutscene_playing = false;
        }
        if input.game_failed {
            rt.game_failed = true;
        }
        if input.deinit_after_tick {
            rt.game_initialized = false;
        }

        let human_finished = rt
            .racing
            .as_ref()
            .is_some_and(|r| r.human_opponent.finished);

        let mut skip_cutscene_check = false;
        if human_finished {
            if !podium {
                let outcome = if let Some(racing) = rt.racing.as_mut() {
                    racing.race_ended = true;
                    racing.rcam_timer = 0;
                    if racing.mission_race
                        || racing.repeat_race
                        || racing.race_mode != RACE_MODE_RACE
                    {
                        0u8 // early return
                    } else {
                        let mut place = racing.human_opponent.place_id;
                        let mut champ_last = false;
                        if racing.race_type == RACE_TYPE_CHAMPIONSHIP
                            && racing.is_last_champ_circuit
                        {
                            champ_last = true;
                            place = racing.championship_pos;
                        }
                        racing.final_positions_faked = true;
                        if champ_last {
                            if place == 1 {
                                1u8 // play movie and return
                            } else {
                                0u8 // return
                            }
                        } else if place > 3 {
                            0u8 // return
                        } else {
                            racing.podium_created = true;
                            2u8 // start podium cutscene
                        }
                    }
                } else {
                    0u8
                };
                match outcome {
                    0 => return,
                    1 => {
                        play_movie(rt);
                        return;
                    }
                    _ => {
                        start_podium_cutscene(rt);
                        podium = true;
                    }
                }
            }
        } else if !podium && rt.racing.is_some() {
            skip_cutscene_check = true;
        }

        if !skip_cutscene_check {
            frames = frames.saturating_add(1);
            if !rt.cutscene_playing {
                if podium {
                    end_podium_cutscene(rt);
                    if let Some(racing) = rt.racing.as_mut() {
                        racing.podium_deleted = true;
                    }
                    return;
                }
                if frames > 20 {
                    return;
                }
            }
        }

        if rt.base_cache_open {
            rt.events.push(format!("base_cache_tick:{time}"));
        }
        if rt.racing.is_some() {
            if let Some(racing) = rt.racing.as_mut() {
                racing.timer_started_count = racing.timer_started_count.saturating_add(1);
            }
            if key == DIK_ESCAPE {
                rt.events.push("pause_all_sounds".to_string());
                let choice = rt.execute_menu(RacingMenuKind::GameMenuRacing);
                rt.events.push("play_all_sounds".to_string());
                match choice {
                    GAMEMENU_RESULT_CONTROLS => {
                        rt.events.push("update_controls".to_string());
                        if let Some(racing) = rt.racing.as_mut() {
                            racing.elapsed_time_added_count =
                                racing.elapsed_time_added_count.saturating_add(1);
                        }
                    }
                    GAMEMENURACING_RESULT_SKIP => {
                        if let Some(racing) = rt.racing.as_mut() {
                            racing.human_opponent.dead = true;
                            racing.elapsed_time_added_count =
                                racing.elapsed_time_added_count.saturating_add(1);
                        }
                    }
                    GAMEMENU_RESULT_EXIT => {
                        rt.set_replay(false, false);
                        return;
                    }
                    _ => {
                        if let Some(racing) = rt.racing.as_mut() {
                            racing.elapsed_time_added_count =
                                racing.elapsed_time_added_count.saturating_add(1);
                        }
                    }
                }
            }
        } else if key == DIK_SPACE && rt.cutscene_playing {
            rt.cutscene_playing = false;
            rt.events.push("cutscene_stop".to_string());
        }

        if rt.present_enabled {
            rt.events.push("present".to_string());
        }
        if rt.silver_screen_active {
            rt.events.push(format!("silver_screen_tick:{time}"));
        }
        if rt.game_failed {
            if let Some(racing) = rt.racing.as_mut() {
                racing.human_opponent.dead = true;
            }
        }
        rt.fpu_control = 0x3f;
    }
}

/// Runs a selected race (standard or mirrored), loops retries, and opens the post-race menu.
///
/// Ported from `RunRacing` (`game/ui/multiloop.cpp`, VA `0x00549920`).
pub fn run_racing(rt: &mut RacingLoopRuntime, result: &mut u32) -> Option<RacingMenuKind> {
    let (mission_base, is_mirror) = match rt.racing.as_ref() {
        Some(r) => (r.current_mission_name().to_string(), r.mirror),
        None => {
            open_menu_scene(rt);
            return None;
        }
    };
    let open_name = if is_mirror {
        format!("{mission_base}_mirror")
    } else {
        mission_base.clone()
    };

    if rt.open_mission(&open_name) {
        rt.events.push("reset_mission_numbers".to_string());
        rt.mission_number = RACING_MISSION_NUMBER;
        rt.mission_number_kept = true;
        if let Some(racing) = rt.racing.as_mut() {
            racing.repeat_race = true;
        }
        let mut repeats = 0usize;
        while rt.racing.as_ref().is_some_and(|r| r.repeat_race) && repeats < rt.max_loop_steps {
            repeats += 1;
            let (replay_mode, mirror_now, m_name) = match rt.racing.as_mut() {
                Some(r) => {
                    r.repeat_race = false;
                    (r.replay, r.mirror, r.current_mission_name().to_string())
                }
                None => break,
            };
            if replay_mode {
                rt.set_replay(false, true);
            } else {
                rt.set_replay(true, false);
            }
            let klz = if mirror_now {
                format!("missions\\{m_name}_mirror\\tree.klz")
            } else {
                format!("missions\\{m_name}\\tree.klz")
            };
            rt.events.push(format!("load_collision:{klz}"));
            rt.game_init();
            game_loop_single_1(rt);
            rt.game_done();
            rt.set_replay(false, false);
        }

        let (race_mode, race_type, is_last, lock_state) = match rt.racing.as_ref() {
            Some(r) => (
                r.race_mode,
                r.race_type,
                r.is_last_champ_circuit,
                r.champ_lock_state,
            ),
            None => (0, 0, false, 0),
        };
        match race_mode {
            RACE_MODE_RACE => {
                *result = RACEMENU_RESULT_NONE;
                open_menu_scene(rt);
                if race_type == RACE_TYPE_CHAMPIONSHIP {
                    if is_last && lock_state == 0 {
                        return Some(RacingMenuKind::Championship(0));
                    }
                    return Some(RacingMenuKind::Championship(1));
                }
                if race_type == RACE_TYPE_SINGLE {
                    return Some(RacingMenuKind::SingleRace(false));
                }
                return Some(RacingMenuKind::SingleRace(true));
            }
            RACE_MODE_PRACTICE | RACE_MODE_QUALIFYING => {
                *result = RACEMENU_RESULT_NONE;
                open_menu_scene(rt);
                if race_type == RACE_TYPE_CHAMPIONSHIP {
                    return Some(RacingMenuKind::Championship(2));
                }
                return Some(RacingMenuKind::SingleRace(true));
            }
            _ => {
                *result = 2;
            }
        }
    }
    open_menu_scene(rt);
    None
}

/// Executes the racing menu loop until the user exits.
///
/// Ported from `ExecuteRacingMenu` (`game/ui/multiloop.cpp`, VA `0x00549b80`).
pub fn execute_racing_menu(rt: &mut RacingLoopRuntime) {
    let mut choice = RACEMENU_RESULT_NONE;
    let mut menu = Some(RacingMenuKind::RacingMain);
    let mut steps = 0usize;

    while choice != RACEMENU_RESULT_EXIT
        && choice != GAMEMENU_RESULT_EXIT
        && menu.is_some()
        && steps < rt.max_loop_steps
    {
        steps += 1;
        let current = menu.take().unwrap_or(RacingMenuKind::RacingMain);
        choice = rt.execute_menu(current);
        match choice {
            RACEMENU_RESULT_PRACTICE => {
                if let Some(racing) = rt.racing.as_mut() {
                    racing.race_mode = RACE_MODE_PRACTICE;
                    racing.saved_laps = racing.laps;
                    racing.laps = 99;
                }
                menu = run_racing(rt, &mut choice);
                choice = RACEMENU_RESULT_NONE;
            }
            RACEMENU_RESULT_QUALIFY => {
                if let Some(racing) = rt.racing.as_mut() {
                    racing.race_mode = RACE_MODE_QUALIFYING;
                    racing.saved_laps = racing.laps;
                    racing.laps = 2;
                }
                menu = run_racing(rt, &mut choice);
                choice = RACEMENU_RESULT_NONE;
            }
            RACEMENU_RESULT_RACE => {
                if let Some(racing) = rt.racing.as_mut() {
                    racing.race_mode = RACE_MODE_RACE;
                }
                menu = run_racing(rt, &mut choice);
                choice = RACEMENU_RESULT_NONE;
            }
            RACEMENU_RESULT_REPLAY => {
                if rt.replay_load_succeeds {
                    if let Some(racing) = rt.racing.as_mut() {
                        racing.race_type = RACE_TYPE_REPLAY;
                        racing.replay = true;
                    }
                    menu = run_racing(rt, &mut choice);
                }
                choice = RACEMENU_RESULT_NONE;
            }
            _ => {}
        }
    }
}

/// Initializes the mission 6 race (`RacingMisse06`) if `CRacing` does not yet exist.
///
/// Ported from `RacingMisse06` (`game/ui/multiloop.cpp`, VA `0x00549d00`).
pub fn racing_misse06(
    rt: &mut RacingLoopRuntime,
    laps: u32,
    opponents: u32,
    circuit: u32,
    car_id: u32,
) {
    if rt.racing.is_none() {
        let mut state = RacingState {
            mission_race: true,
            damage_asked: false,
            difficulty: 1,
            laps: laps.min(i32::MAX as u32) as i32,
            race_type: RACE_TYPE_SINGLE,
            race_mode: RACE_MODE_RACE,
            damage: true,
            ..RacingState::default()
        };
        state.human_opponent.name = "Tommy Angelo".to_string();
        state.human_opponent.car_id = car_id;
        if (circuit as usize) < state.circuits.len() {
            state.current_circuit_idx = circuit as usize;
        }
        state.generate_opponents(opponents);
        rt.racing = Some(state);
    }
}

/// Executes the mission 6 race loop and returns its script status code (1=win, 2=unfinished, 0=lost, 3=no race).
///
/// Ported from `RacingMisse06ExecuteLoop` (`game/ui/multiloop.cpp`, VA `0x00549e20`).
pub fn racing_misse06_execute_loop(rt: &mut RacingLoopRuntime) -> u32 {
    if rt.racing.as_ref().is_some_and(|r| r.mission_race) {
        rt.set_replay(true, false);
        game_loop_single_1(rt);
        let place = rt
            .racing
            .as_ref()
            .map(|r| r.human_opponent.place_id)
            .unwrap_or(0);
        if place == 1 {
            return 1;
        }
        return if place != 0 { 0 } else { 2 };
    }
    3
}

// ============================================================================
// 40-41. Pathweb Helpers: _STDVECTCOPY (0x14cd70) & nodeproc (0x14cf30)
// ============================================================================

/// Connection edge in a pathweb node (`C_web_connection`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WebConnection {
    pub node: u16,
    pub flags: u16,
    pub distance: f32,
}

/// Node in a pathweb graph (`C_web_node`).
#[derive(Debug, Clone, Default)]
pub struct WebNode {
    pub pos: Vec3,
    pub flags: u16,
    pub conns: Vec<WebConnection>,
}

/// Walking path web (`C_web_path`).
#[derive(Debug, Clone, Default)]
pub struct WebPath {
    pub nodes: Vec<WebNode>,
}

/// Appends every element of `src` to the end of `dst`.
///
/// Ported from `_STDVECTCOPY` (`game/ai/pathweb.cpp`, VA `0x0054cd70`).
pub fn std_vect_copy(dst: &mut Vec<u32>, src: &[u32]) {
    dst.extend_from_slice(src);
}

/// Recursive branch-and-bound path search over `WebPath` connections.
///
/// `end(node)` returns: `0` to continue, `1` for goal included, `2` for goal excluded, `3` to prune.
///
/// Ported from `nodeproc` (`game/ai/pathweb.cpp`, VA `0x0054cf30`).
pub fn nodeproc<E, C>(
    web: &WebPath,
    from: u32,
    prev_node: Option<u32>,
    end: &mut E,
    cost: &mut C,
    distance: &mut f32,
    add: f32,
) -> Option<Vec<u32>>
where
    E: FnMut(u16) -> i32,
    C: FnMut(u16, u16, u8) -> f32,
{
    if !distance.is_finite() || !add.is_finite() {
        return None;
    }
    let mut visited = vec![false; web.nodes.len()];
    nodeproc_inner(
        web,
        from,
        prev_node,
        end,
        cost,
        distance,
        add,
        0,
        &mut visited,
    )
}

#[allow(clippy::too_many_arguments)]
fn nodeproc_inner<E, C>(
    web: &WebPath,
    from: u32,
    prev_node: Option<u32>,
    end: &mut E,
    cost: &mut C,
    distance: &mut f32,
    add: f32,
    depth: usize,
    visited: &mut [bool],
) -> Option<Vec<u32>>
where
    E: FnMut(u16) -> i32,
    C: FnMut(u16, u16, u8) -> f32,
{
    if depth >= MAX_NODEPROC_DEPTH {
        return None;
    }
    let from_idx = from as usize;
    if from_idx >= web.nodes.len() || visited[from_idx] {
        return None;
    }
    visited[from_idx] = true;

    let mut result: Option<Vec<u32>> = None;
    let conns = &web.nodes[from_idx].conns;

    for (i, conn) in conns.iter().enumerate() {
        if (conn.flags & (WEBF_ONEWAY | WEBF_BLOCKED)) != 0 {
            continue;
        }
        let to = conn.node as u32;
        if Some(to) == prev_node {
            continue;
        }
        let to_idx = to as usize;
        if to_idx >= web.nodes.len() || (web.nodes[to_idx].flags & WEBF_BLOCKED) != 0 {
            continue;
        }
        let edge_cost = cost(from as u16, conn.node, i.min(255) as u8);
        if !edge_cost.is_finite() {
            continue;
        }
        let total = edge_cost + add;
        if !total.is_finite() {
            continue;
        }
        match end(conn.node) {
            0 if total <= *distance => {
                if let Some(mut sub) = nodeproc_inner(
                    web,
                    to,
                    Some(from),
                    end,
                    cost,
                    distance,
                    total,
                    depth + 1,
                    visited,
                ) {
                    sub.insert(0, from);
                    result = Some(sub);
                }
            }
            1 if total < *distance => {
                result = Some(vec![from, to]);
                *distance = total;
            }
            2 if total < *distance => {
                result = Some(vec![from]);
                *distance = total;
            }
            _ => {}
        }
    }

    visited[from_idx] = false;
    result
}

// ============================================================================
// 42-43. Racing Helpers: GetSegmentIdFromCarIdG (0x1572e0) & PrusecikPrimek (0x157300)
// ============================================================================

/// Car database entry storing its racing segment id.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CarDbEntry {
    pub car_id: u32,
    pub segment_id: u32,
}

/// Car database table queried by `get_segment_id_from_car_id_g`.
#[derive(Debug, Clone, Default)]
pub struct CarDatabase {
    pub cars: Vec<CarDbEntry>,
}

/// Returns the racing segment id for `car_id`, or `None` if absent.
///
/// Ported from `GetSegmentIdFromCarIdG` (`game/ui/racing.cpp`, VA `0x005572e0`).
pub fn get_segment_id_from_car_id_g(db: &CarDatabase, car_id: u32) -> Option<u32> {
    db.cars
        .iter()
        .find(|c| c.car_id == car_id)
        .map(|c| c.segment_id)
}

/// Result of a 2D line-line intersection (`PrusecikPrimek`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LineIntersection2D {
    pub hit: Vec2,
    pub t: f32,
    pub s: f32,
}

/// Computes the intersection of infinite lines `p + t * p_dir` and `q + s * q_dir`.
///
/// Ported from `PrusecikPrimek` (`game/ui/racing.cpp`, VA `0x00557300`).
pub fn prusecik_primek(p: Vec2, p_dir: Vec2, q: Vec2, q_dir: Vec2) -> Option<LineIntersection2D> {
    let cross = p_dir.x * q_dir.y - p_dir.y * q_dir.x;
    if !cross.is_finite() || is_abs_mrg_zero(cross) {
        return None;
    }
    let t = ((p.y - q.y) * q_dir.x - (p.x - q.x) * q_dir.y) / cross;
    if !t.is_finite() {
        return None;
    }
    let hit = Vec2::new(p.x + p_dir.x * t, p.y + p_dir.y * t);
    if !hit.x.is_finite() || !hit.y.is_finite() {
        return None;
    }
    let s = if q_dir.x != 0.0 {
        (hit.x - q.x) / q_dir.x
    } else if q_dir.y != 0.0 {
        (hit.y - q.y) / q_dir.y
    } else {
        return None;
    };
    if !s.is_finite() {
        return None;
    }
    Some(LineIntersection2D { hit, t, s })
}

// ============================================================================
// Unit Tests
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;

    fn approx_eq(a: f32, b: f32, eps: f32) -> bool {
        (a - b).abs() <= eps
    }

    #[test]
    fn test_transparent_model_size_threshold_and_recursion() {
        let mut scene = SceneGraph::default();
        let root = scene.add_frame(SceneFrame {
            frame_type: FrameType::Model,
            hr_bbox: BBox {
                min: Vec3::ZERO,
                max: Vec3::new(3.0, 1.0, 1.0),
            },
            world_scale: Vec3::new(1.0, 1.0, 1.0),
            ..SceneFrame::default()
        });
        let child_obj = scene.add_frame(SceneFrame {
            frame_type: FrameType::Visual,
            visual_type: VisualType::Object,
            ..SceneFrame::default()
        });
        let child_dummy = scene.add_frame(SceneFrame {
            frame_type: FrameType::Dummy,
            ..SceneFrame::default()
        });
        let grand_obj = scene.add_frame(SceneFrame {
            frame_type: FrameType::Visual,
            visual_type: VisualType::Object,
            ..SceneFrame::default()
        });
        scene.link_child(child_obj, Some(root));
        scene.link_child(child_dummy, Some(root));
        scene.link_child(grand_obj, Some(child_dummy));

        transparent_model(&mut scene, root, true);
        assert_eq!(
            scene.transparent_objects,
            vec![(grand_obj, 700), (child_obj, 700)]
        );

        // Small model (< 2.0 in every axis after world_scale.y) is skipped when `on == true`.
        scene.transparent_objects.clear();
        scene.frames[root].hr_bbox.max = Vec3::new(1.5, 1.5, 1.5);
        transparent_model(&mut scene, root, true);
        assert!(scene.transparent_objects.is_empty());

        // Non-finite scale is safely ignored.
        scene.frames[root].world_scale.y = f32::NAN;
        transparent_model(&mut scene, root, true);
        assert!(scene.transparent_objects.is_empty());
    }

    #[test]
    fn test_unlink_all_frame_child() {
        let mut scene = SceneGraph::default();
        let parent = scene.add_frame(SceneFrame::default());
        let c1 = scene.add_frame(SceneFrame::default());
        let c2 = scene.add_frame(SceneFrame::default());
        scene.link_child(c1, Some(parent));
        scene.link_child(c2, Some(parent));

        assert_eq!(unlink_all_frame_child(&mut scene, parent), 2);
        assert!(scene.frames[parent].children.is_empty());
        assert_eq!(scene.frames[c1].parent, None);
        assert_eq!(scene.frames[c2].parent, None);
        assert_eq!(unlink_all_frame_child(&mut scene, 999), 0);
    }

    #[test]
    fn test_cb_enum_roof() {
        let mut roofs = Vec::new();
        let f_ok = SceneFrame {
            id: 7,
            property: "prefix [DEFORM ROOF] suffix".to_string(),
            ..SceneFrame::default()
        };
        let f_other = SceneFrame {
            id: 8,
            property: "[DEFORM DOOR]".to_string(),
            ..SceneFrame::default()
        };
        let f_short = SceneFrame {
            id: 9,
            property: "[DEFORM]".to_string(),
            ..SceneFrame::default()
        };
        assert_eq!(cb_enum_roof(&f_ok, &mut roofs), EnumRet::Ok);
        assert_eq!(cb_enum_roof(&f_other, &mut roofs), EnumRet::Ok);
        assert_eq!(cb_enum_roof(&f_short, &mut roofs), EnumRet::Ok);
        assert_eq!(roofs, vec![7]);
    }

    #[test]
    fn test_cb_enum_prop_all_tags() {
        let mut scene = SceneGraph::default();
        let root = scene.add_frame(SceneFrame {
            property: "~E~CRZ45~DCS".to_string(),
            pos: Vec3::new(1.0, 2.0, 3.0),
            ..SceneFrame::default()
        });
        let dummy = scene.add_frame(SceneFrame {
            frame_type: FrameType::Dummy,
            property: "~CX10~DCC".to_string(),
            pos: Vec3::new(0.0, 1.0, 0.0),
            scale: Vec3::new(2.0, 2.0, 2.0),
            dummy_bbox: BBox {
                min: Vec3::new(-1.0, -1.0, -1.0),
                max: Vec3::new(1.0, 2.0, 1.0),
            },
            ..SceneFrame::default()
        });
        scene.link_child(dummy, Some(root));

        let mut car = CarExState::default();
        let mut rng = DeterministicRng::new(42);
        cb_enum_prop(&scene, root, &mut car, &mut rng);

        assert_eq!(car.exh_tops.len(), 1);
        assert_eq!(car.claps.len(), 2);
        assert!(car.claps[0].rotate);
        assert_eq!(car.claps[0].axis, Vec3::new(0.0, 0.0, 1.0));
        assert!(approx_eq(car.claps[0].amplitude, 45.0 * 0.017_45, 1e-5));
        assert!(!car.claps[1].rotate);
        assert!(approx_eq(car.claps[1].amplitude, 0.01, 1e-6));
        assert!(car.has_truck_pos);
        assert_eq!(car.truck_pos, Vec3::new(1.0, 2.0, 3.0));
        assert_eq!(car.dcs.len(), 1);
        assert_eq!(car.dcs[0].coll_type, DYNCOLL_OBB);
        assert_eq!(car.dyn_colls.as_ref().map(Vec::len), Some(1));
    }

    #[test]
    fn test_crash_model_and_actors_pipeline() {
        let mut scene = SceneGraph::default();
        let sector = scene.add_frame(SceneFrame {
            frame_type: FrameType::Sector,
            ..SceneFrame::default()
        });
        scene.primary_sector = Some(sector);

        let model = scene.add_frame(SceneFrame {
            frame_type: FrameType::Model,
            file_name: "models\\crate.i3d".to_string(),
            world_pos: Vec3::new(10.0, 0.0, 5.0),
            ..SceneFrame::default()
        });
        let visual = scene.add_frame(SceneFrame {
            frame_type: FrameType::Visual,
            visual_type: VisualType::Object,
            property: "a;P1;".to_string(),
            projector_mode: 2,
            ..SceneFrame::default()
        });
        scene.link_child(visual, Some(model));

        let mut colls = CollisionRegistry {
            headers: vec![
                CollisionHeader {
                    frame_id: model,
                    flags: 0,
                },
                CollisionHeader {
                    frame_id: visual,
                    flags: 0,
                },
            ],
            scripted_hierarchy_hit: None,
        };

        let mut cache = CrashModelCache::default();
        cache.models.insert(
            "crate_c1.i3d".to_string(),
            vec![ModelPieceTemplate {
                name: "piece0".to_string(),
                frame_type: FrameType::Visual,
                visual_type: VisualType::Object,
                property: ";GD+X20M5N3L7I2V4T1H;".to_string(),
                world_pos: Vec3::new(10.0, 1.0, 5.0),
                children: Vec::new(),
            }],
        );

        let mut levels = -1;
        let mut physics = true;
        assert!(do_change(&scene, model, &mut levels, &mut physics));
        assert_eq!(levels, 1);
        assert!(physics);

        let mut game = CrashGameContext::default();
        assert!(create_crash_model(
            &mut scene,
            &cache,
            &mut colls,
            &mut game,
            visual,
            CrashImpact {
                pos: Vec3::new(10.0, 0.5, 5.0),
                dir: Vec3::new(0.0, 0.0, 1.0),
                power: 40.0,
            },
        ));

        assert!(!scene.frames[model].on);
        assert_eq!(scene.frames[visual].projector_mode, 0);
        assert_eq!(game.hidden_frames, vec![model]);
        assert_eq!(game.deleted_semaphores, vec![model]);
        assert_eq!(game.deleted_telephones, vec![model]);
        assert!(colls
            .headers
            .iter()
            .all(|h| (h.flags & COLLHF_DISABLED) != 0));
        assert_eq!(game.temporary_actors.len(), 1);
        let actor = &game.temporary_actors[0];
        assert_eq!(actor.model_name.as_deref(), Some("crate_c"));
        assert!(approx_eq(actor.health, 18.0, 1e-5));
        assert!(approx_eq(actor.piece_weight, 5.0, 1e-5));
        assert_eq!(actor.material_id, 3);
        assert_eq!(actor.particle, 7);
        assert_eq!(actor.hit_sound, 2);
        assert_eq!(actor.material, 4);
        assert!(actor.hit_sound_restart);
        assert!(actor.actors_found);
        assert_eq!(game.hydrants.len(), 1);

        // Verify do_change '.' and 'Z' flags.
        scene.frames[visual].property = ";.ZP3;".to_string();
        assert!(!do_change(&scene, model, &mut levels, &mut physics));
        assert_eq!(levels, 3);
        assert!(!physics);
    }

    #[test]
    fn test_human_look_to_and_move_to() {
        let mut h = HumanMovementState {
            pos: Vec3::ZERO,
            dir: Vec3::new(0.0, 0.0, 1.0),
            speed_property: 1.0,
            ..HumanMovementState::default()
        };

        // Turning right slowly with step animation.
        assert!(human_look_to(
            &mut h,
            Vec3::new(1.0, 0.0, 0.0),
            100,
            true,
            false
        ));
        assert_eq!(h.next_anim_id, ANIM_RIGHT1);

        // Large turn (> 2.09 rad) triggers ANIM_TURN1.
        h.dir = Vec3::new(0.0, 0.0, 1.0);
        assert!(human_look_to(
            &mut h,
            Vec3::new(0.0, 0.0, -5.0),
            50,
            true,
            false
        ));
        assert_eq!(h.next_anim_id, ANIM_TURN1);

        // Snapping directly to target when rotation covers remaining angle.
        h.dir = Vec3::new(0.0, 0.0, 1.0);
        assert!(!human_look_to(
            &mut h,
            Vec3::new(0.1, 0.0, 1.0),
            500,
            false,
            true
        ));

        // Walking toward a far point.
        h.dir = Vec3::new(0.0, 0.0, 1.0);
        let mut dest = Vec3::new(0.0, 0.0, 10.0);
        let moving = human_move_to(
            &mut h,
            &mut dest,
            HumanMoveOptions {
                time: 100,
                run: true,
                run_limit: 5,
                snap: false,
                straight: false,
            },
        );
        assert!(moving);
        assert_eq!(h.last_action, HumanMoveAction::GoFront(true));

        // Close arrival with snap.
        let mut near = Vec3::new(0.0, 0.5, 0.05);
        let moving_near = human_move_to(
            &mut h,
            &mut near,
            HumanMoveOptions {
                time: 200,
                run: false,
                run_limit: 0,
                snap: true,
                straight: false,
            },
        );
        assert!(!moving_near);
        assert!(approx_eq(h.pos.z, 0.05, 1e-5));
    }

    #[test]
    fn test_spread_dir() {
        let mut rng = DeterministicRng::new(7);
        let mut dir = Vec3::new(0.0, 0.0, 1.0);
        spread_dir(&mut dir, Vec3::ZERO, &mut rng);
        assert_eq!(dir, Vec3::new(0.0, 0.0, 1.0));

        spread_dir(&mut dir, Vec3::new(0.3, 0.0, 0.0), &mut rng);
        assert!(approx_eq(dir.magnitude(), 1.0, 1e-5));
        assert_ne!(dir, Vec3::new(0.0, 0.0, 1.0));
    }

    #[test]
    fn test_patch_file_roundtrip_and_errors() {
        let encode = |text: &[u8], idx: i32| -> Vec<u8> {
            let key = (idx.rem_euclid(13) + 0x85) as u8;
            let mut buf = (text.len() as u32).to_le_bytes().to_vec();
            for &b in text {
                buf.push(b ^ key);
            }
            buf
        };

        let mut payload = Vec::new();
        payload.extend_from_slice(&encode(b"mise01\0", 0));
        payload.extend_from_slice(&0u32.to_le_bytes());
        payload.extend_from_slice(&encode(b"frameA\0", 0));
        payload.extend_from_slice(&encode(b"end\0", 0));

        let total_size = (6 + payload.len()) as u32;
        let mut file_bytes = Vec::new();
        file_bytes.extend_from_slice(&CT_PROG_CHANGES.to_le_bytes());
        file_bytes.extend_from_slice(&total_size.to_le_bytes());
        file_bytes.extend_from_slice(&payload);

        let mut changes = Vec::new();
        assert_eq!(load_patch_file(&file_bytes, &mut changes), Ok(1));
        assert_eq!(changes[0].mission.as_deref(), Some(b"mise01\0".as_slice()));
        assert_eq!(changes[0].program, None);
        assert_eq!(changes[0].frame.as_deref(), Some(b"frameA\0".as_slice()));
        assert_eq!(changes[0].source.as_deref(), Some(b"end\0".as_slice()));

        assert_eq!(unload_patch_files(&mut changes), 1);
        assert!(changes.is_empty());

        // Truncated & malformed inputs are rejected cleanly without panic.
        assert_eq!(
            load_patch_file(&[0x64, 0x00], &mut changes),
            Err(PatchError::TruncatedHeader)
        );
        let bad_len = [0x64, 0x00, 10, 0, 0, 0, 0xff, 0xff, 0xff, 0x7f];
        assert_eq!(
            load_patch_file(&bad_len, &mut changes),
            Err(PatchError::LengthLimitExceeded)
        );
    }

    #[test]
    fn test_scalar_and_vector_math_helpers() {
        assert_eq!(max_f32(1.5, -2.0), 1.5);
        assert_eq!(max_f32(-3.0, -1.0), -1.0);
        assert_eq!(max_i32(10, -5), 10);
        assert_eq!(max_i32(-5, -2), -2);
        assert_eq!(min_u32(7, 3), 3);
        assert_eq!(min_u32(2, 9), 2);

        let v = scalar_mul_vec3(2.5, Vec3::new(1.0, -2.0, 4.0));
        assert_eq!(v, Vec3::new(2.5, -5.0, 10.0));

        let u = Vec3::new(3.0, 4.0, 5.0);
        assert_eq!(up_cross(u), Vec3::new(5.0, 0.0, -3.0));
        assert_eq!(cross_up(u), Vec3::new(-5.0, 0.0, 3.0));

        let frm = SceneFrame {
            hr_bbox: BBox {
                min: Vec3::new(0.0, 0.0, 0.0),
                max: Vec3::new(2.0, 4.0, 2.0),
            },
            world_matrix: Mat4::IDENTITY,
            ..SceneFrame::default()
        };
        let mut pts = Vec::new();
        assert!(!get_bound_points_2d(&mut pts, None));
        assert!(get_bound_points_2d(&mut pts, Some(&frm)));
        assert_eq!(pts.len(), 4);
        assert!(approx_eq(pts[0].x, -0.7, 1e-5));
        assert!(approx_eq(pts[2].x, 2.7, 1e-5));
    }

    #[test]
    fn test_cb_enum_lights_and_deform() {
        let mut scene = SceneGraph::default();
        let root = scene.add_frame(SceneFrame::default());
        let tram = scene.add_frame(SceneFrame::default());
        scene.link_child(tram, Some(root));
        let l_on = scene.add_frame(SceneFrame {
            property: "rail_light_on".to_string(),
            ..SceneFrame::default()
        });
        let l_off = scene.add_frame(SceneFrame {
            property: "RAIL_LIGHT_OFF".to_string(),
            ..SceneFrame::default()
        });
        let l_proj = scene.add_frame(SceneFrame {
            property: "RAIL_PROJECTOR".to_string(),
            pos: Vec3::new(0.0, 1.0, 2.0),
            ..SceneFrame::default()
        });

        let mut ctx = EnumLightsContext {
            parent_frame_id: tram,
            night_mission: true,
            game_effects: OPTION_HIGH,
            allow_projector_create: true,
            allow_texture_load: true,
            tram_lights: Vec::new(),
        };
        assert_eq!(cb_enum_lights(&mut scene, l_on, &mut ctx), EnumRet::Ok);
        assert_eq!(cb_enum_lights(&mut scene, l_off, &mut ctx), EnumRet::Ok);
        assert_eq!(cb_enum_lights(&mut scene, l_proj, &mut ctx), EnumRet::Ok);
        assert!(scene.frames[l_on].on);
        assert!(!scene.frames[l_off].on);
        assert_eq!(ctx.tram_lights.len(), 1);
        let proj_id = ctx.tram_lights[0].projector_frame_id;
        assert_eq!(
            scene.frames[proj_id].projector_texture.as_deref(),
            Some("railprojector.bmp")
        );
        assert!(scene.frames[proj_id].projector_orthogonal);

        // Deform zone enumeration
        let mut meshes = MeshStore::default();
        let m0 = meshes.add_mesh(vec![Vec3::new(1.0, 2.0, 3.0)]);
        let mut dfrm = SceneFrame {
            id: 5,
            property: "[DEFORM BUMPER]".to_string(),
            mesh_id: Some(m0),
            ..SceneFrame::default()
        };
        let mut zones = Vec::new();
        assert_eq!(
            cb_enum_deform(&mut dfrm, &mut meshes, &mut zones),
            EnumRet::Ok
        );
        assert_eq!(zones.len(), 1);
        assert_eq!(zones[0].zone_type, DeformZoneType::Bumper);
        assert_ne!(zones[0].mesh_id, m0);
    }

    #[test]
    fn test_wide_to_char() {
        let wide: Vec<u16> = "Ahoj\u{010D}\0extra".encode_utf16().collect();
        let out = wide_to_char(&wide, 16);
        assert_eq!(out, vec![b'A', b'h', b'o', b'j', 0xE8, 0]);
        let truncated = wide_to_char(&wide, 3);
        assert_eq!(truncated, vec![b'A', b'h', b'o', 0]);
    }

    #[test]
    fn test_console_lifecycle_and_render() {
        let mut sys = ConsoleSubsystem::default();
        // Build minimal fnt_matrix.bin with width = 0.5 for 'A' (65).
        let mut matrix = vec![0u8; 256 * 20];
        let base = 65 * 20;
        matrix[base + 16..base + 20].copy_from_slice(&0.5f32.to_le_bytes());
        sys.fnt_matrix_bytes = Some(matrix);

        assert!(consoles_init(&mut sys));
        assert!(sys.fonty.is_some());
        assert!(approx_eq(sys.fnt_table[65].width, 0.5, 1e-6));

        let mut c = ConsoleInstance::default();
        c.text_lines.push(ConsoleLine {
            text: "A A".to_string(),
            r: -1,
            g: -1,
            b: -1,
            id: 0,
            x: -1.0,
            y: -1.0,
        });
        let cid = sys.add_console(c);
        console_reg(&mut sys, cid, CONREG_CLEAR | CONREG_RENDER);
        console_reg(&mut sys, cid, 0);
        assert_eq!(sys.registered[0].count, 2);

        let drawn = console_render(&mut sys);
        assert_eq!(drawn, 1);
        assert!(sys.use_zb);
        assert_eq!(sys.alpha_state, ALPHASTATE_TEST);
        assert_eq!(sys.draw_batches, vec![4]); // 2 'A' quads = 4 triangles
        assert!(sys.consoles[cid].text_lines.is_empty()); // CONREG_CLEAR

        console_unreg(&mut sys, cid);
        assert_eq!(sys.registered.len(), 1);
        console_unreg(&mut sys, cid);
        assert!(sys.registered.is_empty());

        consoles_done(&mut sys);
        assert_eq!(sys.fonty_released_count, 1);
    }

    #[test]
    fn test_multiloop_racing_and_podium_flows() {
        let mut rt = RacingLoopRuntime::default();
        racing_misse06(&mut rt, 5, 4, 0, 43);
        assert!(rt.racing.as_ref().is_some_and(|r| r.mission_race));
        assert_eq!(rt.racing.as_ref().map(|r| r.opponents.len()), Some(4));

        // Mission 6 win path
        rt.game_initialized = true;
        rt.frame_inputs.push_back(LoopFrameInput {
            finish_human: true,
            human_place_override: Some(1),
            ..LoopFrameInput::default()
        });
        assert_eq!(racing_misse06_execute_loop(&mut rt), 1);

        // ExecuteRacingMenu -> Practice -> Exit
        let mut rt2 = RacingLoopRuntime {
            racing: Some(RacingState {
                race_type: RACE_TYPE_CHAMPIONSHIP,
                is_last_champ_circuit: true,
                champ_lock_state: 0,
                championship_pos: 1,
                ..RacingState::default()
            }),
            ..RacingLoopRuntime::default()
        };
        rt2.menu_choices.push_back(RACEMENU_RESULT_RACE);
        rt2.menu_choices.push_back(RACEMENU_RESULT_EXIT);
        // Frame 1: human finishes championship final in 1st -> triggers PlayMovie
        rt2.frame_inputs.push_back(LoopFrameInput {
            finish_human: true,
            human_place_override: Some(1),
            ..LoopFrameInput::default()
        });
        // Movie frame: deinit
        rt2.frame_inputs.push_back(LoopFrameInput {
            deinit_after_tick: true,
            ..LoopFrameInput::default()
        });
        execute_racing_menu(&mut rt2);
        assert!(rt2.events.iter().any(|e| e == "mission_open:fmvchamp"));
        assert!(rt2.events.iter().any(|e| e == "mission_open:00menu"));

        // Direct podium cutscene start/end verification
        let mut rt3 = RacingLoopRuntime {
            racing: Some(RacingState::default()),
            ..RacingLoopRuntime::default()
        };
        start_podium_cutscene(&mut rt3);
        assert!(rt3.record_playing);
        assert!(rt3.widescreen_on);
        assert!(rt3.camera_locked);
        assert!(!rt3.player_idle_anims);
        assert!(rt3.events.iter().any(|e| e == "load_diff:difrace6.chg"));

        end_podium_cutscene(&mut rt3);
        assert!(!rt3.record_playing);
        assert!(!rt3.widescreen_on);
        assert!(!rt3.camera_locked);
        assert!(rt3.player_idle_anims);
        assert_eq!(rt3.skip_frames, 2);
    }

    #[test]
    fn test_pathweb_copy_and_nodeproc() {
        let mut dst = vec![1, 2];
        std_vect_copy(&mut dst, &[3, 4]);
        assert_eq!(dst, vec![1, 2, 3, 4]);

        let web = WebPath {
            nodes: vec![
                WebNode {
                    conns: vec![
                        WebConnection {
                            node: 1,
                            flags: 0,
                            distance: 2.0,
                        },
                        WebConnection {
                            node: 2,
                            flags: 0,
                            distance: 10.0,
                        },
                    ],
                    ..WebNode::default()
                },
                WebNode {
                    conns: vec![WebConnection {
                        node: 2,
                        flags: 0,
                        distance: 3.0,
                    }],
                    ..WebNode::default()
                },
                WebNode::default(),
            ],
        };

        let mut best = 100.0;
        let path = nodeproc(
            &web,
            0,
            None,
            &mut |n| if n == 2 { 1 } else { 0 },
            &mut |from, _, ci| web.nodes[from as usize].conns[ci as usize].distance,
            &mut best,
            0.0,
        );
        assert_eq!(path, Some(vec![0, 1, 2]));
        assert!(approx_eq(best, 5.0, 1e-5));
    }

    #[test]
    fn test_racing_segment_and_line_intersection() {
        let db = CarDatabase {
            cars: vec![
                CarDbEntry {
                    car_id: 10,
                    segment_id: 4,
                },
                CarDbEntry {
                    car_id: 22,
                    segment_id: 9,
                },
            ],
        };
        assert_eq!(get_segment_id_from_car_id_g(&db, 22), Some(9));
        assert_eq!(get_segment_id_from_car_id_g(&db, 99), None);

        let hit = prusecik_primek(
            Vec2::new(0.0, 0.0),
            Vec2::new(1.0, 0.0),
            Vec2::new(2.0, -3.0),
            Vec2::new(0.0, 1.0),
        )
        .expect("perpendicular lines must intersect");
        assert!(approx_eq(hit.hit.x, 2.0, 1e-5));
        assert!(approx_eq(hit.hit.y, 0.0, 1e-5));
        assert!(approx_eq(hit.t, 2.0, 1e-5));
        assert!(approx_eq(hit.s, 3.0, 1e-5));

        // Parallel & NaN lines return None.
        assert!(prusecik_primek(
            Vec2::new(0.0, 0.0),
            Vec2::new(1.0, 1.0),
            Vec2::new(0.0, 1.0),
            Vec2::new(2.0, 2.0),
        )
        .is_none());
        assert!(prusecik_primek(
            Vec2::new(f32::NAN, 0.0),
            Vec2::new(1.0, 0.0),
            Vec2::new(0.0, 0.0),
            Vec2::new(0.0, 1.0),
        )
        .is_none());
    }

    #[test]
    fn test_cb_enum_deform_all_zone_types_and_cancel() {
        let mut meshes = MeshStore::default();
        let src = meshes.add_mesh(vec![Vec3::ZERO]);
        let cases = [
            ("[DEFORM BODY]", DeformZoneType::Body),
            ("[DEFORM BUMPER]", DeformZoneType::Bumper),
            ("[DEFORM GLASS]", DeformZoneType::Glass),
            ("[DEFORM LIGHT]", DeformZoneType::Light),
            ("[DEFORM SPZ]", DeformZoneType::Spz),
            ("[DEFORM MIRROR]", DeformZoneType::Mirror),
            ("[DEFORM WING]", DeformZoneType::Wing),
            ("[DEFORM DOOR]", DeformZoneType::Door),
            ("[DEFORM ROOF]", DeformZoneType::Roof),
        ];
        let mut zones = Vec::new();
        for (idx, (prop, expected)) in cases.iter().enumerate() {
            let mut f = SceneFrame {
                id: idx,
                property: (*prop).to_string(),
                mesh_id: Some(src),
                ..SceneFrame::default()
            };
            assert_eq!(cb_enum_deform(&mut f, &mut meshes, &mut zones), EnumRet::Ok);
            assert_eq!(zones.last().map(|z| z.zone_type), Some(*expected));
        }
        assert_eq!(zones.len(), 9);

        // Missing source mesh cancels enumeration.
        let mut f_no_mesh = SceneFrame {
            id: 99,
            property: "[DEFORM BODY]".to_string(),
            mesh_id: None,
            ..SceneFrame::default()
        };
        assert_eq!(
            cb_enum_deform(&mut f_no_mesh, &mut meshes, &mut zones),
            EnumRet::Cancel
        );
    }

    #[test]
    fn test_human_move_to_side_steps_and_vehicle_guard() {
        let mut h = HumanMovementState {
            vehicle: OccupiedVehicle::Car,
            ..HumanMovementState::default()
        };
        assert!(human_look_to(
            &mut h,
            Vec3::new(5.0, 0.0, 0.0),
            100,
            true,
            false
        ));
        let mut target = Vec3::new(5.0, 0.0, 0.0);
        assert!(human_move_to(
            &mut h,
            &mut target,
            HumanMoveOptions::default()
        ));

        // Close target at 90 degrees right -> GoRight(false)
        let mut h2 = HumanMovementState {
            pos: Vec3::ZERO,
            dir: Vec3::new(0.0, 0.0, 1.0),
            speed_property: 1.0,
            ..HumanMovementState::default()
        };
        let mut right_target = Vec3::new(0.5, 0.0, 0.0);
        assert!(human_move_to(
            &mut h2,
            &mut right_target,
            HumanMoveOptions {
                time: 50,
                run: false,
                run_limit: 0,
                snap: false,
                straight: false,
            },
        ));
        assert_eq!(h2.last_action, HumanMoveAction::GoRight(false));
    }

    #[test]
    fn test_game_loop_escape_menu_and_podium_exit() {
        let mut rt = RacingLoopRuntime {
            racing: Some(RacingState {
                race_type: RACE_TYPE_SINGLE,
                race_mode: RACE_MODE_RACE,
                ..RacingState::default()
            }),
            game_initialized: true,
            active_cheat_key: b'X',
            ..RacingLoopRuntime::default()
        };
        // Frame 1: cheat key clears replace_car; Frame 2: recover car; Frame 3: escape -> exit
        rt.frame_inputs.push_back(LoopFrameInput {
            cheat_key: b'X',
            replace_car_pressed: true,
            ..LoopFrameInput::default()
        });
        rt.frame_inputs.push_back(LoopFrameInput {
            replace_car_pressed: true,
            ..LoopFrameInput::default()
        });
        rt.frame_inputs.push_back(LoopFrameInput {
            key: DIK_ESCAPE,
            ..LoopFrameInput::default()
        });
        rt.menu_choices.push_back(GAMEMENU_RESULT_EXIT);
        game_loop_single_1(&mut rt);
        assert!(rt.events.iter().any(|e| e == "cheat_consumed"));
        assert_eq!(
            rt.racing.as_ref().map(|r| r.human_opponent.recover_count),
            Some(1)
        );
        assert!(!rt.replay_record);
    }

    #[test]
    fn test_read_patch_string_negative_index_and_nodeproc_cycle() {
        let key = ((-1i32).rem_euclid(13) + 0x85) as u8;
        let encoded = [b'H' ^ key, b'i' ^ key];
        let mut off = 0usize;
        let decoded =
            read_patch_string(&encoded, &mut off, 2, -1).expect("negative index rem_euclid");
        assert_eq!(decoded, b"Hi");

        // Cyclic graph with blocked edge and end=2 (exclude goal).
        let web = WebPath {
            nodes: vec![
                WebNode {
                    conns: vec![
                        WebConnection {
                            node: 1,
                            flags: WEBF_ONEWAY,
                            distance: 1.0,
                        },
                        WebConnection {
                            node: 1,
                            flags: 0,
                            distance: 4.0,
                        },
                    ],
                    ..WebNode::default()
                },
                WebNode {
                    conns: vec![
                        WebConnection {
                            node: 0,
                            flags: 0,
                            distance: 1.0,
                        },
                        WebConnection {
                            node: 2,
                            flags: 0,
                            distance: 2.0,
                        },
                    ],
                    ..WebNode::default()
                },
                WebNode::default(),
            ],
        };
        let mut best = 50.0;
        let path = nodeproc(
            &web,
            0,
            None,
            &mut |n| if n == 2 { 2 } else { 0 },
            &mut |from, _, ci| web.nodes[from as usize].conns[ci as usize].distance,
            &mut best,
            0.0,
        );
        assert_eq!(path, Some(vec![0, 1]));
        assert!(approx_eq(best, 6.0, 1e-5));
    }

    #[test]
    fn test_create_crash_actors_oob_and_cyclic_parent_guards() {
        let mut scene = SceneGraph::default();
        let sector = scene.add_frame(SceneFrame {
            name: "Primary".to_string(),
            frame_type: FrameType::Sector,
            ..SceneFrame::default()
        });
        scene.primary_sector = Some(sector);
        let a = scene.add_frame(SceneFrame {
            name: "A".to_string(),
            frame_type: FrameType::Dummy,
            ..SceneFrame::default()
        });
        let b = scene.add_frame(SceneFrame {
            name: "B".to_string(),
            frame_type: FrameType::Dummy,
            ..SceneFrame::default()
        });
        // Out-of-bounds parent on `a`.
        scene.frames[a].parent = Some(9999);

        let mut cache = CrashModelCache::default();
        cache.models.insert(
            "box_c1.i3d".to_string(),
            vec![ModelPieceTemplate {
                name: "piece".to_string(),
                property: "W10".to_string(),
                frame_type: FrameType::Visual,
                ..ModelPieceTemplate::default()
            }],
        );

        let colls = CollisionRegistry {
            scripted_hierarchy_hit: Some(a),
            ..CollisionRegistry::default()
        };
        let mut game = CrashGameContext::default();
        let params = CrashActorsParams {
            frame_id: a,
            pos: Vec3::ZERO,
            dir: Vec3::new(1.0, 0.0, 0.0),
            power: 5.0,
            name: "box_c1.i3d",
            numbered: true,
            number: 1,
            levels: 100,
            all_roots: false,
            physics: true,
        };
        assert!(create_crash_actors(
            &mut scene, &cache, &colls, &mut game, &params
        ));

        // Cyclic parent links (`a` <-> `b`) must terminate at MAX_FRAME_DEPTH.
        scene.frames[a].parent = Some(b);
        scene.frames[b].parent = Some(a);
        let mut params_cycle = params;
        params_cycle.levels = i32::MAX;
        assert!(create_crash_actors(
            &mut scene,
            &cache,
            &colls,
            &mut game,
            &params_cycle
        ));
    }

    #[test]
    fn test_read_patch_string_offset_past_end_and_overflow() {
        let data = [0x11u8, 0x22, 0x33];

        // Offset past end with zero length must fail without panicking.
        let mut off = 10usize;
        assert_eq!(
            read_patch_string(&data, &mut off, 0, 0),
            Err(PatchError::TruncatedPayload)
        );
        assert_eq!(off, 10);

        // Offset + len overflow must fail cleanly.
        let mut off_max = usize::MAX;
        assert_eq!(
            read_patch_string(&data, &mut off_max, 1, 0),
            Err(PatchError::TruncatedPayload)
        );
        assert_eq!(off_max, usize::MAX);

        // Exact end with zero length succeeds.
        let mut off_end = data.len();
        assert_eq!(read_patch_string(&data, &mut off_end, 0, 0), Ok(Vec::new()));
        assert_eq!(off_end, data.len());
    }

    #[test]
    fn test_get_segment_id_from_car_id_g_no_positional_fallback() {
        let db = CarDatabase {
            cars: vec![
                CarDbEntry {
                    car_id: 10,
                    segment_id: 4,
                },
                CarDbEntry {
                    car_id: 22,
                    segment_id: 9,
                },
            ],
        };
        assert_eq!(get_segment_id_from_car_id_g(&db, 10), Some(4));
        assert_eq!(get_segment_id_from_car_id_g(&db, 22), Some(9));
        // Indices 0 and 1 exist in the Vec, but car_id 0 and 1 are absent.
        assert_eq!(get_segment_id_from_car_id_g(&db, 0), None);
        assert_eq!(get_segment_id_from_car_id_g(&db, 1), None);
    }
}
