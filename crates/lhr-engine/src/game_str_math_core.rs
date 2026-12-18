#![forbid(unsafe_code)]
//! Remaining Game.exe C_str / S_vector / Math / Mission / Recorder / Rmorf /
//! TShift / Effects / Cache Helpers (Game.exe) - ported from mafia-re.

use std::collections::BTreeMap;
use std::f32::consts::PI;
use std::rc::Rc;

// ---------------------------------------------------------------------------
// Engine / Game Constants
// ---------------------------------------------------------------------------

/// Engine near-zero threshold (`ls3df.h`: `MRG_ZERO`).
pub const MRG_ZERO: f32 = 1e-8;

/// Actor type id for `C_seagull` (`C_actor.h`: `ACTOR_SEAGULL`).
pub const ACTOR_SEAGULL: i32 = 0x17;

/// Hit type for gunshot (`C_actor.h`: `HIT_SHOT`).
pub const HIT_SHOT: i32 = 0;

/// Seagull states (`C_recorder.h`).
pub const SEAGULL_STATE_0: i32 = 0;
pub const SEAGULL_RESPAWN: i32 = 1;
pub const SEAGULL_FLYING: i32 = 2;
pub const SEAGULL_FALLING: i32 = 4;

/// Maximum planes stored in `C_seagull` (`C_recorder.h`).
pub const SEAGULL_MAX_PLANES: usize = 18;

/// Effect item types (`C_effects.h`).
pub const EFFECT_ITEM_EFFECT: i32 = 1;
pub const EFFECT_ITEM_PART: i32 = 2;
pub const EFFECT_ITEM_SUBPART: i32 = 3;

/// Rmorf bounds (`C_rmorf.cpp`).
pub const RMORF_MAX_REGIONS: usize = 16;
pub const RMORF_MAX_LEVELS: usize = 8;

/// Texture shift target flags (`tshift.h`).
pub const TSHIFT_TEXTURE: u16 = 1;
pub const TSHIFT_ENVIRONMENT: u16 = 2;

/// Frame types (`I3d_common.h`: `I3D_FRAME_TYPE`).
pub const FRAME_NULL: i32 = 0;
pub const FRAME_VISUAL: i32 = 1;
pub const FRAME_LIGHT: i32 = 2;
pub const FRAME_CAMERA: i32 = 3;
pub const FRAME_SOUND: i32 = 4;
pub const FRAME_SECTOR: i32 = 5;
pub const FRAME_DUMMY: i32 = 6;
pub const FRAME_MODEL: i32 = 9;
pub const FRAME_OCCLUDER: i32 = 12;
pub const FRAME_AREA: i32 = 14;

/// Visual fourcc types (`I3d_common.h`: `I3D_VISUAL_TYPE`).
pub const I3D_VISUAL_OBJECT: u32 = 0x5f4a_424f;
pub const I3D_VISUAL_LIT_OBJECT: u32 = 0x5041_4d4c;

/// Light mode flag backfilled for scene2.bin versions before 5.10 (`I3d_light.h`).
pub const I3DLIGHTMODE_LIGHTNESS: u32 = 0x40;

/// Sector sound data indices (`I3d_sector.h`).
pub const SSD_ROOM_LF: u16 = 0;
pub const SSD_ROOM: u16 = 11;
pub const SSD_REFLECTIONS_PAN: u16 = 20;
pub const SSD_REVERB_PAN: u16 = 21;

/// `C_mission::OpenBin` return codes (`Mission.h`).
pub const OPENBIN_OK: i32 = 0;
pub const OPENBIN_CORRUPTED: i32 = 1;
pub const OPENBIN_NOFILE: i32 = 3;

/// `scene2.bin` chunk types (`Mission.cpp`).
pub const CT_SCENE: u16 = 0x4c53;
pub const CT_VERSION: u16 = 0x0001;
pub const CT_CAMERA_FOV: u16 = 0x3010;
pub const CT_CAMERA_RANGE: u16 = 0x3011;
pub const CT_CAMERA_ORTHOGONAL: u16 = 0x3012;
pub const CT_CAMERA_ORTHO_SCALE: u16 = 0x3013;
pub const CT_BG_COLOR: u16 = 0x3200;
pub const CT_BACKDROP_RANGE: u16 = 0x3211;
pub const CT_OBJECTS: u16 = 0x4000;
pub const CT_OBJECT: u16 = 0x4010;
pub const CT_NAME: u16 = 0x0010;
pub const CT_POS: u16 = 0x0020;
pub const CT_ROT: u16 = 0x0022;
pub const CT_WORLD_POS: u16 = 0x002c;
pub const CT_SCALE: u16 = 0x002d;
pub const CT_MODEL: u16 = 0x2012;
pub const CT_FRAME_TYPE: u16 = 0x4011;
pub const CT_VISUAL_TYPE: u16 = 0x4012;
pub const CT_PARENT: u16 = 0x4020;
pub const CT_HIDDEN: u16 = 0x4033;
pub const CT_LIGHT: u16 = 0x4040;
pub const CT_LIGHT_TYPE: u16 = 0x4041;
pub const CT_LIGHT_POWER: u16 = 0x4042;
pub const CT_LIGHT_COLOR: u16 = 0x0026;
pub const CT_LIGHT_CONE: u16 = 0x4043;
pub const CT_LIGHT_RANGE: u16 = 0x4044;
pub const CT_LIGHT_MODE: u16 = 0x4045;
pub const CT_LIGHT_SECTOR: u16 = 0x4046;
pub const CT_DUMMY_BBOX: u16 = 0x4050;
pub const CT_SOUND: u16 = 0x4060;
pub const CT_SOUND_TYPE: u16 = 0x4061;
pub const CT_SOUND_VOLUME: u16 = 0x4062;
pub const CT_SOUND_OUTVOL: u16 = 0x4063;
pub const CT_SOUND_CONE: u16 = 0x4064;
pub const CT_SOUND_RANGE: u16 = 0x4065;
pub const CT_SOUND_LOOP: u16 = 0x4066;
pub const CT_SOUND_UNKNOWN_4067: u16 = 0x4067;
pub const CT_SOUND_RANGE_VOL: u16 = 0x4068;
pub const CT_SOUND_SECTOR: u16 = 0xb200;
pub const CT_SOUND_AREA: u16 = 0xb201;
pub const CT_SOUND_FREQUENCY: u16 = 0xb800;
pub const CT_OCCLUDER: u16 = 0x4083;
pub const CT_CHANGE_VISUAL_TYPE: u16 = 0x4090;
pub const CT_LIGHTMAP: u16 = 0x40a0;
pub const CT_UNKNOWN_B100: u16 = 0xb100;
pub const CT_LENSFLARE: u16 = 0xb110;
pub const CT_LENSFLARE_SIZE: u16 = 0xb112;
pub const CT_LENSFLARE_INTENSITY: u16 = 0xb113;
pub const CT_LENSFLARE_TEST_INTERVAL: u16 = 0xb114;
pub const CT_LENSFLARE_FADE_IN: u16 = 0xb115;
pub const CT_LENSFLARE_FADE_OUT: u16 = 0xb116;
pub const CT_LENSFLARE_RANGE: u16 = 0xb117;
pub const CT_AREA: u16 = 0xb151;
pub const CT_SECTOR_SOUND_DATA: u16 = 0xb400;
pub const CT_SECTOR_SOUND_DATA2: u16 = 0xb401;
pub const CT_TSHIFTS: u16 = 0xae02;
pub const CT_TSHIFT: u16 = 0xae03;
pub const CT_ACTORS: u16 = 0xae20;
pub const CT_ACTOR: u16 = 0xae21;
pub const CT_ACTOR_TYPE: u16 = 0xae22;
pub const CT_ACTOR_FRAME: u16 = 0xae23;
pub const CT_ACTOR_DATA: u16 = 0xae24;
pub const CT_WEB: u16 = 0xae40;
pub const CT_ROADS: u16 = 0xae41;
pub const CT_SCRIPTS: u16 = 0xae50;
pub const CT_SCRIPT: u16 = 0xae51;
pub const CT_WEATHER_PARAMS: u16 = 0xaef0;
pub const CT_WEATHER_DUMMIES: u16 = 0xaef1;
pub const CT_MISSION_DATA: u16 = 0xafff;

/// Object dirty flags applied at the end of each `CT_OBJECT` (`Mission.cpp`).
const OBJF_POS: u32 = 0x1;
const OBJF_ROT: u32 = 0x2;
const OBJF_SCALE: u32 = 0x4;
const OBJF_PARENT: u32 = 0x10;
const OBJF_LIGHT: u32 = 0x20;
const OBJF_SOUND: u32 = 0x40;
const OBJF_OCCLUDER: u32 = 0x200;
const OBJF_VISUAL: u32 = 0x400;
const OBJF_HIDDEN: u32 = 0x1_0000;
const OBJF_CREATED: u32 = 0x2_0000;
const OBJF_AREA: u32 = 0x10_0000;
const OBJF_SECTOR: u32 = 0x20_0000;

/// Packed `C_str::C_rep` header size in Game.exe (`ref: 4 + size: 4 + data[1]: 1`).
pub const CSTR_REP_HEADER_SIZE: usize = 9;
/// Defensive upper bound on allocated `CStr` byte length.
pub const MAX_CSTR_LEN: usize = 1024 * 1024;
/// Maximum formatted length of `fstring` (`char buf[1000]` -> 999 chars + NUL).
pub const FSTRING_MAX_LEN: usize = 999;
/// Fixed buffer size of `S_cutscene_anim_name::name`.
pub const ANIM_NAME_BUF_LEN: usize = 0x30;
/// Defensive cap on cutscene animation names.
pub const MAX_ANIM_NAMES: usize = 65_536;
/// Defensive cap on visuals per rmorf set.
pub const MAX_RMORF_VISUALS: usize = 16_384;
/// Defensive cap on chained rmorf sets.
pub const MAX_RMORF_SETS: usize = 16_384;
/// Defensive traversal depth cap for frame trees and chunk nesting.
pub const MAX_DEPTH: usize = 256;
/// Defensive cap on chunk iterations in `OpenBin`.
pub const MAX_CHUNKS: usize = 1_000_000;
/// Defensive cap on vertices/faces in occluder/area chunks.
pub const MAX_MESH_ELEMENTS: usize = 1_000_000;

// ---------------------------------------------------------------------------
// 1. Math Helpers: Vec2 (`S_vector2`) and Vec3 (`S_vector`) + Quat / BBox
// ---------------------------------------------------------------------------

/// 2D vector (`I3d_math.h`: `S_vector2`).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Vec2 {
    pub x: f32,
    pub y: f32,
}

impl Vec2 {
    pub const fn new(x: f32, y: f32) -> Self {
        Self { x, y }
    }

    pub fn is_finite(self) -> bool {
        self.x.is_finite() && self.y.is_finite()
    }

    pub fn dot(self, other: Self) -> f32 {
        self.x * other.x + self.y * other.y
    }

    /// Port of `S_vector2::Magnitude` (Game.exe RVA `0x2550`).
    pub fn magnitude(self) -> f32 {
        if !self.is_finite() {
            return 0.0;
        }
        let sq = self.x * self.x + self.y * self.y;
        if !sq.is_finite() || sq <= 0.0 {
            return 0.0;
        }
        sq.sqrt()
    }

    /// Normalizes in place when length exceeds `MRG_ZERO` (`I3d_math.h`).
    pub fn normalize(&mut self) {
        let len = self.magnitude();
        if len > MRG_ZERO && len.is_finite() {
            self.x /= len;
            self.y /= len;
        }
    }

    /// Port of `S_vector2::DistanceToLine` (Game.exe RVA `0x2570`).
    ///
    /// Computes signed distance from `self` to the line through `p` along `dir`,
    /// positive on its left (using normalized perpendicular `(-dir.y, dir.x)`).
    pub fn distance_to_line(self, p: Self, dir: Self) -> f32 {
        if !self.is_finite() || !p.is_finite() || !dir.is_finite() {
            return 0.0;
        }
        let mut n = Self::new(-dir.y, dir.x);
        n.normalize();
        let d = self.dot(n) - p.dot(n);
        if d.is_finite() {
            d
        } else {
            0.0
        }
    }
}

/// 3D vector (`I3d_math.h`: `S_vector`).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Vec3 {
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

impl Vec3 {
    pub const fn new(x: f32, y: f32, z: f32) -> Self {
        Self { x, y, z }
    }

    pub const fn zero() -> Self {
        Self {
            x: 0.0,
            y: 0.0,
            z: 0.0,
        }
    }

    pub fn is_finite(self) -> bool {
        self.x.is_finite() && self.y.is_finite() && self.z.is_finite()
    }

    pub fn vec_add(self, other: Self) -> Self {
        Self::new(self.x + other.x, self.y + other.y, self.z + other.z)
    }

    pub fn vec_sub(self, other: Self) -> Self {
        Self::new(self.x - other.x, self.y - other.y, self.z - other.z)
    }

    pub fn scale(self, s: f32) -> Self {
        Self::new(self.x * s, self.y * s, self.z * s)
    }

    pub fn dot(self, other: Self) -> f32 {
        self.x * other.x + self.y * other.y + self.z * other.z
    }

    pub fn square(self) -> f32 {
        self.x * self.x + self.y * self.y + self.z * self.z
    }

    pub fn magnitude(self) -> f32 {
        if !self.is_finite() {
            return 0.0;
        }
        let sq = self.square();
        if !sq.is_finite() || sq < MRG_ZERO {
            return 0.0;
        }
        if (sq - 1.0).abs() < MRG_ZERO {
            return 1.0;
        }
        sq.sqrt()
    }

    /// Port of `S_vector::GetNormal` (Game.exe RVA `0x1a06b0`).
    ///
    /// Computes the unnormalized triangle normal `(w1 - v1) x (u1 - v1)` into `self`.
    pub fn get_normal(&mut self, u1: Self, v1: Self, w1: Self) {
        if !u1.is_finite() || !v1.is_finite() || !w1.is_finite() {
            *self = Self::zero();
            return;
        }
        let u = w1.vec_sub(v1);
        let v = u1.vec_sub(v1);
        let nx = u.y * v.z - u.z * v.y;
        let ny = u.z * v.x - u.x * v.z;
        let nz = u.x * v.y - u.y * v.x;
        let out = Self::new(nx, ny, nz);
        *self = if out.is_finite() { out } else { Self::zero() };
    }

    /// Port of `S_vector::DistanceToPlane(const S_vector &, const S_vector &)`
    /// (Game.exe RVA `0x1b1330`).
    ///
    /// Signed distance from the plane through `p` with normal `n`: `self.dot(n) - p.dot(n)`.
    pub fn distance_to_plane(self, p: Self, n: Self) -> f32 {
        if !self.is_finite() || !p.is_finite() || !n.is_finite() {
            return 0.0;
        }
        let d = self.dot(n) - p.dot(n);
        if d.is_finite() {
            d
        } else {
            0.0
        }
    }

    /// 3D point-to-line distance (`I3d_math.h`: `S_vector::DistanceToLine`),
    /// returning `None` if `dir` is degenerate (`len_2 < MRG_ZERO`) or inputs are non-finite.
    pub fn distance_to_line_checked(self, p: Self, dir: Self) -> Option<f32> {
        if !self.is_finite() || !p.is_finite() || !dir.is_finite() {
            return None;
        }
        let len_2 = dir.square();
        if !len_2.is_finite() || len_2 < MRG_ZERO {
            return None;
        }
        let u = dir.dot(self.vec_sub(p)) / len_2;
        if !u.is_finite() {
            return None;
        }
        let closest = p.vec_add(dir.scale(u));
        let dist = closest.vec_sub(self).magnitude();
        if dist.is_finite() {
            Some(dist)
        } else {
            None
        }
    }
}

/// Rotation quaternion (`I3d_math.h`: `S_quat`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Quat {
    pub s: f32,
    pub v: Vec3,
}

impl Default for Quat {
    fn default() -> Self {
        Self::identity()
    }
}

impl Quat {
    pub const fn identity() -> Self {
        Self {
            s: 1.0,
            v: Vec3::zero(),
        }
    }

    pub fn is_finite(self) -> bool {
        self.s.is_finite() && self.v.is_finite()
    }
}

/// Plane (`I3d_math.h`: `S_plane`).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Plane {
    pub normal: Vec3,
    pub d: f32,
}

/// Axis-aligned bounding box (`I3d_math.h`: `I3D_bbox`).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct BBox {
    pub min: Vec3,
    pub max: Vec3,
}

impl BBox {
    pub fn is_finite(self) -> bool {
        self.min.is_finite() && self.max.is_finite()
    }
}

/// 4x4 row-major matrix (`I3d_math.h`: `S_matrix`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Mat4 {
    pub m: [[f32; 4]; 4],
}

impl Default for Mat4 {
    fn default() -> Self {
        Self::identity()
    }
}

impl Mat4 {
    pub const fn identity() -> Self {
        Self {
            m: [
                [1.0, 0.0, 0.0, 0.0],
                [0.0, 1.0, 0.0, 0.0],
                [0.0, 0.0, 1.0, 0.0],
                [0.0, 0.0, 0.0, 1.0],
            ],
        }
    }
}

// ---------------------------------------------------------------------------
// 2. Reference-Counted String: CStrRep (`C_str::C_rep`) & CStr (`C_str`)
// ---------------------------------------------------------------------------

/// Backing buffer of `CStr` (`common/C_str.h`: `C_str::C_rep`).
///
/// Tracks the original reference count (`ref_count`), logical byte length (`size`),
/// packed allocation byte footprint (`alloc_bytes = 9 + size`), and NUL-terminated
/// payload bytes (`data`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CStrRep {
    pub ref_count: u32,
    pub size: usize,
    pub alloc_bytes: usize,
    pub data: Vec<u8>,
}

impl CStrRep {
    /// Port of `C_str::C_rep::operator new` (Game.exe RVA `0x1454c0`).
    ///
    /// Computes the packed allocation size `CSTR_REP_HEADER_SIZE (9) + len`,
    /// rejecting overflows or lengths exceeding `MAX_CSTR_LEN`, and allocates
    /// a zero-initialized backing representation with `len + 1` payload bytes.
    pub fn alloc_for_len(base_size: usize, len: usize) -> Option<Self> {
        if len > MAX_CSTR_LEN {
            return None;
        }
        let alloc_bytes = base_size.checked_add(len)?;
        let buf_len = len.checked_add(1)?;
        let mut data = Vec::new();
        data.try_reserve_exact(buf_len).ok()?;
        data.resize(buf_len, 0);
        Some(Self {
            ref_count: 0,
            size: len,
            alloc_bytes,
            data,
        })
    }

    /// Port of `C_str::C_rep::C_rep(const char *, int)` (Game.exe RVA `0x8c50`).
    ///
    /// Copies `len` bytes from `src` (padding with NUL if `src` is shorter),
    /// writes the trailing NUL terminator, and initializes `ref_count = 1`.
    pub fn new(src: &[u8], len: i32) -> Option<Self> {
        if len < 0 {
            return None;
        }
        let n = len as usize;
        let mut rep = Self::alloc_for_len(CSTR_REP_HEADER_SIZE, n)?;
        rep.ref_count = 1;
        let copy_len = n.min(src.len());
        rep.data[..copy_len].copy_from_slice(&src[..copy_len]);
        rep.data[n] = 0;
        Some(rep)
    }

    /// Concatenating constructor (`C_rep(s1, s2, len1, len2)`).
    pub fn from_concat(s1: &[u8], s2: &[u8], len1: usize, len2: usize) -> Option<Self> {
        let total = len1.checked_add(len2)?;
        let mut rep = Self::alloc_for_len(CSTR_REP_HEADER_SIZE, total)?;
        rep.ref_count = 1;
        let c1 = len1.min(s1.len());
        let c2 = len2.min(s2.len());
        rep.data[..c1].copy_from_slice(&s1[..c1]);
        rep.data[len1..len1 + c2].copy_from_slice(&s2[..c2]);
        rep.data[total] = 0;
        Some(rep)
    }

    /// Port of `C_str::C_rep::Release` (Game.exe RVA `0x3310`).
    ///
    /// Decrements `ref_count`; returns `true` when the count drops to zero
    /// (indicating the buffer is freed).
    pub fn release(&mut self) -> bool {
        self.ref_count = self.ref_count.saturating_sub(1);
        if self.ref_count == 0 {
            self.data.clear();
            self.size = 0;
            true
        } else {
            false
        }
    }

    pub fn payload(&self) -> &[u8] {
        let end = self.size.min(self.data.len());
        &self.data[..end]
    }
}

/// ASCII case-folding matching `C_str::ToUpper` (`common/C_str.h`).
#[inline]
fn cstr_to_upper(b: u8) -> u8 {
    if b.is_ascii_lowercase() {
        b.wrapping_sub(b'a').wrapping_add(b'A')
    } else {
        b
    }
}

/// Scans C-string length up to first NUL byte.
#[inline]
fn c_strlen(bytes: &[u8]) -> usize {
    bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len())
}

/// Reference-counted string (`common/C_str.h`: `C_str`).
#[derive(Debug, Default)]
pub struct CStr {
    rep: Option<Rc<std::cell::RefCell<CStrRep>>>,
}

impl Clone for CStr {
    fn clone(&self) -> Self {
        if let Some(rc) = &self.rep {
            let mut r = rc.borrow_mut();
            r.ref_count = r.ref_count.saturating_add(1);
        }
        Self {
            rep: self.rep.clone(),
        }
    }
}

impl PartialEq for CStr {
    fn eq(&self, other: &Self) -> bool {
        match (&self.rep, &other.rep) {
            (None, None) => true,
            (Some(a), Some(b)) if Rc::ptr_eq(a, b) => true,
            _ => self.as_bytes() == other.as_bytes(),
        }
    }
}

impl Eq for CStr {}

impl CStr {
    pub const fn empty() -> Self {
        Self { rep: None }
    }

    pub fn from_cstr_bytes(cp: Option<&[u8]>) -> Self {
        let mut s = Self::empty();
        s.assign_cstr(cp);
        s
    }

    pub fn from_text(text: &str) -> Self {
        Self::from_cstr_bytes(Some(text.as_bytes()))
    }

    pub fn size(&self) -> usize {
        self.rep.as_ref().map_or(0, |r| r.borrow().size)
    }

    pub fn ref_count(&self) -> u32 {
        self.rep.as_ref().map_or(0, |r| r.borrow().ref_count)
    }

    /// Returns the string bytes (without NUL terminator), or empty slice if null.
    pub fn as_bytes(&self) -> Vec<u8> {
        match &self.rep {
            Some(r) => r.borrow().payload().to_vec(),
            None => Vec::new(),
        }
    }

    /// Port of `C_str::~C_str` (Game.exe RVA `0x33a0`).
    ///
    /// Releases the shared representation if present and resets `self` to empty.
    pub fn destroy(&mut self) {
        if let Some(rc) = self.rep.take() {
            rc.borrow_mut().release();
        }
    }

    /// Port of `C_str::operator const char *` (Game.exe RVA `0x33c0`).
    ///
    /// Returns the string contents as a Rust `String` (or `""` when `rep` is null,
    /// mirroring the C++ return of `(const char *)&rep` which reads as `""`).
    pub fn as_cstr(&self) -> String {
        match &self.rep {
            Some(rc) => {
                let borrow = rc.borrow();
                let slice = borrow.payload();
                let len = c_strlen(slice);
                String::from_utf8_lossy(&slice[..len]).into_owned()
            }
            None => String::new(),
        }
    }

    /// Port of `C_str::operator=(const char *)` (Game.exe RVA `0x33d0`).
    ///
    /// Allocates the replacement `CStrRep` first (when `cp` is `Some`), releases
    /// the previous `CStrRep` if present, and installs the new one.
    pub fn assign_cstr(&mut self, cp: Option<&[u8]>) -> &mut Self {
        let new_rep = match cp {
            None => None,
            Some(bytes) => {
                let len = c_strlen(bytes);
                let len_i32 = i32::try_from(len).ok();
                len_i32
                    .and_then(|n| CStrRep::new(bytes, n))
                    .map(|r| Rc::new(std::cell::RefCell::new(r)))
            }
        };
        if let Some(old) = self.rep.take() {
            old.borrow_mut().release();
        }
        self.rep = new_rep;
        self
    }

    /// Port of `C_str::operator+(const char *) const` (Game.exe RVA `0x3450`).
    ///
    /// Returns a new `CStr` holding `self` concatenated with `cp`. If `self`
    /// has no representation, constructs a `CStr` directly from `cp`.
    pub fn concat_cstr(&self, cp: &[u8]) -> Self {
        let Some(rc) = &self.rep else {
            return Self::from_cstr_bytes(Some(cp));
        };
        let borrow = rc.borrow();
        let len1 = borrow.size;
        let len2 = c_strlen(cp);
        let new_rep = CStrRep::from_concat(borrow.payload(), cp, len1, len2)
            .map(|r| Rc::new(std::cell::RefCell::new(r)));
        Self { rep: new_rep }
    }

    /// Port of `C_str::Match(const C_str &) const` (Game.exe RVA `0x35d0`).
    ///
    /// Case-insensitive wildcard match against `mask`:
    /// - Empty string matches only an empty mask.
    /// - `*` matches the remainder of the string immediately.
    /// - `?` matches any single non-NUL byte.
    /// - Any other byte matches case-insensitively via ASCII `ToUpper`.
    pub fn match_mask(&self, mask: &Self) -> bool {
        let l1 = self.size();
        let l2 = mask.size();
        if l1 == 0 || l2 == 0 {
            return l1 == l2;
        }
        let s1 = self.as_bytes();
        let s2 = mask.as_bytes();
        let n1 = c_strlen(&s1);
        let n2 = c_strlen(&s2);
        let mut i = 0usize;
        loop {
            let c2 = if i < n2 { s2[i] } else { 0 };
            let c1 = if i < n1 { s1[i] } else { 0 };
            match c2 {
                0 => return c1 == 0,
                b'*' => return true,
                b'?' => {
                    if c1 == 0 {
                        return false;
                    }
                }
                other => {
                    if cstr_to_upper(c1) != cstr_to_upper(other) {
                        return false;
                    }
                }
            }
            i = i.saturating_add(1);
        }
    }
}

impl Drop for CStr {
    fn drop(&mut self) {
        self.destroy();
    }
}

// ---------------------------------------------------------------------------
// 3. Effects Hierarchy Destructors (`C_effects.h`)
// ---------------------------------------------------------------------------

/// Base fields shared by `C_effect`, `C_effect_part`, and `C_effect_subpart`.
#[derive(Debug, Clone, Default)]
pub struct EffectItem {
    pub item_type: i32,
    pub name: CStr,
}

/// Particle effect subpart (`C_effects.h`: `C_effect_subpart`).
#[derive(Debug, Clone)]
pub struct EffectSubpart {
    pub base: EffectItem,
    pub dir: Vec3,
    pub dir_spread: Vec3,
    pub rot_speed: Vec3,
    pub duration: i32,
    pub duration_range: i32,
    pub scale: Vec3,
    pub scale_range: Vec3,
    pub transparency: f32,
    pub transparency_range: f32,
    pub speed_change: f32,
    pub speed_change_range: f32,
    pub flags: i32,
    pub gravity: f32,
    pub destroyed: bool,
}

impl Default for EffectSubpart {
    fn default() -> Self {
        Self::new()
    }
}

impl EffectSubpart {
    pub fn new() -> Self {
        Self {
            base: EffectItem {
                item_type: EFFECT_ITEM_SUBPART,
                name: CStr::empty(),
            },
            dir: Vec3::new(0.0, 1.0, 0.0),
            dir_spread: Vec3::zero(),
            rot_speed: Vec3::zero(),
            duration: 1000,
            duration_range: 0,
            scale: Vec3::new(1.0, 1.0, 1.0),
            scale_range: Vec3::zero(),
            transparency: 1.0,
            transparency_range: 0.0,
            speed_change: 0.0,
            speed_change_range: 0.0,
            flags: 1,
            gravity: 9.8,
            destroyed: false,
        }
    }

    /// Port of `C_effect_subpart::~C_effect_subpart` (Game.exe RVA `0x4beb0`).
    ///
    /// Releases the inherited `C_effect_item::name` string buffer.
    pub fn destroy(&mut self) {
        self.base.name.destroy();
        self.base.item_type = 0;
        self.destroyed = true;
    }
}

/// Particle effect part (`C_effects.h`: `C_effect_part`).
#[derive(Debug, Clone)]
pub struct EffectPart {
    pub base: EffectItem,
    pub subparts: Vec<EffectSubpart>,
    pub frame: CStr,
    pub offset: Vec3,
    pub offset_spread: Vec3,
    pub dir: Vec3,
    pub dir_spread: Vec3,
    pub speed: f32,
    pub speed_spread: f32,
    pub scale: Vec3,
    pub scale_spread: Vec3,
    pub transparency: f32,
    pub transparency_spread: f32,
    pub rate: f32,
    pub burst: i32,
    pub rate_fall: f32,
    pub fall_delay: f32,
    pub repeats: f32,
    pub restart_delay: f32,
    pub blend: i32,
    pub variant: f32,
    pub flags: i32,
    pub destroyed: bool,
}

impl Default for EffectPart {
    fn default() -> Self {
        Self::new()
    }
}

impl EffectPart {
    pub fn new() -> Self {
        Self {
            base: EffectItem {
                item_type: EFFECT_ITEM_PART,
                name: CStr::empty(),
            },
            subparts: Vec::new(),
            frame: CStr::empty(),
            offset: Vec3::zero(),
            offset_spread: Vec3::zero(),
            dir: Vec3::zero(),
            dir_spread: Vec3::zero(),
            speed: 1.0,
            speed_spread: 0.0,
            scale: Vec3::new(1.0, 1.0, 1.0),
            scale_spread: Vec3::zero(),
            transparency: 1.0,
            transparency_spread: 0.0,
            rate: 0.0,
            burst: 0,
            rate_fall: 0.0,
            fall_delay: 0.0,
            repeats: 0.0,
            restart_delay: 0.0,
            blend: 0,
            variant: 0.0,
            flags: 0,
            destroyed: false,
        }
    }

    /// Port of `C_effect_part::~C_effect_part` (Game.exe RVA `0x4bef0`).
    ///
    /// Pops and destroys every child subpart from the back, then releases
    /// `frame` and the inherited `name`.
    pub fn destroy(&mut self) {
        while let Some(mut subpart) = self.subparts.pop() {
            subpart.destroy();
        }
        self.frame.destroy();
        self.base.name.destroy();
        self.base.item_type = 0;
        self.destroyed = true;
    }

    /// Port of `C_effect_part::scalar deleting destructor` (Game.exe RVA `0x4bed0`).
    ///
    /// Runs `destroy()` and returns `true` if `flags & 1 != 0` (heap free requested).
    pub fn scalar_deleting_destroy(&mut self, flags: u32) -> bool {
        self.destroy();
        (flags & 1) != 0
    }
}

/// Top-level effect table entry (`C_effects.h`: `C_effect`).
#[derive(Debug, Clone)]
pub struct Effect {
    pub base: EffectItem,
    pub parts: Vec<EffectPart>,
    pub offset: Vec3,
    pub offset_spread: Vec3,
    pub model: CStr,
    pub local_dir: bool,
    pub local_pos: bool,
    pub destroyed: bool,
}

impl Default for Effect {
    fn default() -> Self {
        Self::new()
    }
}

impl Effect {
    pub fn new() -> Self {
        Self {
            base: EffectItem {
                item_type: EFFECT_ITEM_EFFECT,
                name: CStr::empty(),
            },
            parts: Vec::new(),
            offset: Vec3::zero(),
            offset_spread: Vec3::zero(),
            model: CStr::empty(),
            local_dir: false,
            local_pos: false,
            destroyed: false,
        }
    }

    /// Port of `C_effect::~C_effect` (Game.exe RVA `0x4bff0`).
    ///
    /// Pops and destroys every child part from the back, then releases
    /// `model` and the inherited `name`.
    pub fn destroy(&mut self) {
        while let Some(mut part) = self.parts.pop() {
            part.destroy();
        }
        self.model.destroy();
        self.base.name.destroy();
        self.base.item_type = 0;
        self.destroyed = true;
    }
}

// ---------------------------------------------------------------------------
// 4. `S_help::SwitchLightMap` (`C_program.cpp`)
// ---------------------------------------------------------------------------

/// Scene frame node for hierarchical lightmap level switching.
#[derive(Debug, Clone)]
pub struct LightMapFrame {
    pub frame_type: i32,
    pub visual_type: u32,
    pub constructed_levels: Vec<bool>,
    pub active_level: i32,
    pub children: Vec<LightMapFrame>,
}

impl LightMapFrame {
    pub fn new(frame_type: i32, visual_type: u32) -> Self {
        Self {
            frame_type,
            visual_type,
            constructed_levels: Vec::new(),
            active_level: 0,
            children: Vec::new(),
        }
    }

    fn has_constructed_level(&self, level: i32) -> bool {
        if level < 0 {
            return false;
        }
        self.constructed_levels
            .get(level as usize)
            .copied()
            .unwrap_or(false)
    }
}

/// Port of `S_help::SwitchLightMap` (Game.exe RVA `0x7bb40`).
///
/// Switches the active lightmap level on `frm` if it is an `I3D_VISUAL_LIT_OBJECT`
/// with `level` constructed, then recurses into non-`FRAME_SECTOR` children up to
/// `MAX_DEPTH`. Returns the number of lit objects updated.
pub fn switch_light_map(frm: &mut LightMapFrame, level: i32) -> usize {
    switch_light_map_inner(frm, level, 0)
}

fn switch_light_map_inner(frm: &mut LightMapFrame, level: i32, depth: usize) -> usize {
    if depth >= MAX_DEPTH {
        return 0;
    }
    let mut switched = 0usize;
    if frm.frame_type == FRAME_VISUAL
        && frm.visual_type == I3D_VISUAL_LIT_OBJECT
        && frm.has_constructed_level(level)
    {
        frm.active_level = level;
        switched = switched.saturating_add(1);
    }
    for child in &mut frm.children {
        if child.frame_type != FRAME_SECTOR {
            switched = switched.saturating_add(switch_light_map_inner(child, level, depth + 1));
        }
    }
    switched
}

// ---------------------------------------------------------------------------
// 5. Cutscene Animation Names, Track & Anim Destructors (`C_recorder.cpp`/`.h`)
// ---------------------------------------------------------------------------

/// Fixed 48-byte NUL-terminated animation name entry (`S_cutscene_anim_name`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CutsceneAnimName {
    pub id: i32,
    pub name: Vec<u8>,
    pub value: i32,
}

impl CutsceneAnimName {
    pub fn from_parts(id: i32, name_bytes: &[u8]) -> Self {
        let mut buf = vec![0u8; ANIM_NAME_BUF_LEN];
        let src_len = c_strlen(name_bytes).min(ANIM_NAME_BUF_LEN - 1);
        buf[..src_len].copy_from_slice(&name_bytes[..src_len]);
        buf[src_len] = 0;
        Self {
            id,
            name: buf,
            value: 0,
        }
    }

    pub fn name_slice(&self) -> &[u8] {
        let end = c_strlen(&self.name);
        &self.name[..end]
    }

    pub fn name_str(&self) -> String {
        String::from_utf8_lossy(self.name_slice()).into_owned()
    }
}

/// Cutscene animation name table (`C_recorder.h`: `C_cutscene_anim_names`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CutsceneAnimNames {
    items: Vec<CutsceneAnimName>,
    last_id: i32,
}

impl Default for CutsceneAnimNames {
    fn default() -> Self {
        Self::new()
    }
}

impl CutsceneAnimNames {
    pub fn new() -> Self {
        Self {
            items: Vec::new(),
            last_id: 0x100,
        }
    }

    pub fn last_id(&self) -> i32 {
        self.last_id
    }

    /// Port of `C_cutscene_anim_names::NewId` (Game.exe RVA `0x19b610`).
    pub fn new_id(&mut self) -> i32 {
        self.last_id = self.last_id.wrapping_add(1);
        self.last_id
    }

    /// Port of `C_cutscene_anim_names::AddItem` (Game.exe RVA `0x19b620`).
    pub fn add_item(&mut self, id: i32, name: &str) -> bool {
        if self.items.len() >= MAX_ANIM_NAMES {
            return false;
        }
        self.items
            .push(CutsceneAnimName::from_parts(id, name.as_bytes()));
        true
    }

    /// Port of `C_cutscene_anim_names::FindId` (Game.exe RVA `0x19b740`).
    pub fn find_id(&self, name: &str) -> i32 {
        let needle = name.as_bytes();
        let needle_len = c_strlen(needle);
        for item in &self.items {
            if item.name_slice() == &needle[..needle_len] {
                return item.id;
            }
        }
        -1
    }

    /// Port of `C_cutscene_anim_names::GetName` (Game.exe RVA `0x19b7c0`).
    pub fn get_name(&self, id: i32) -> Option<String> {
        for item in &self.items {
            if item.id == id {
                return Some(item.name_str());
            }
        }
        None
    }

    /// Port of `C_cutscene_anim_names::GetValue` (Game.exe RVA `0x19b800`).
    pub fn get_value(&self, id: i32) -> i32 {
        for item in &self.items {
            if item.id == id {
                return item.value;
            }
        }
        0
    }

    /// Port of `C_cutscene_anim_names::SetValue` (Game.exe RVA `0x19b840`).
    ///
    /// Updates `value` on every item matching `id` (matching the C++ loop).
    pub fn set_value(&mut self, id: i32, value: i32) {
        for item in &mut self.items {
            if item.id == id {
                item.value = value;
            }
        }
    }

    /// Port of `C_cutscene_anim_names::GetNumItems` (Game.exe RVA `0x19b880`).
    pub fn get_num_items(&self) -> i32 {
        i32::try_from(self.items.len()).unwrap_or(i32::MAX)
    }

    /// Port of `C_cutscene_anim_names::Reset` (Game.exe RVA `0x19b890`).
    ///
    /// Drops all items while preserving `last_id` (matching C++ `Reset`).
    pub fn reset(&mut self) {
        self.items.clear();
    }

    /// Port of `C_cutscene_anim_names::LoadDta` (Game.exe RVA `0x19bab0`).
    ///
    /// Deserializes `num_items: i32`, `last_id: i32`, followed by `num_items`
    /// records of `(id: i32, name: [u8; 48])` with `value = 0`. Validates total
    /// length and caps before allocating and commits atomically on success.
    pub fn load_dta(&mut self, data: &[u8]) -> bool {
        if data.len() < 8 {
            return false;
        }
        let num_items = i32::from_le_bytes([data[0], data[1], data[2], data[3]]);
        let new_last_id = i32::from_le_bytes([data[4], data[5], data[6], data[7]]);
        if num_items < 0 {
            return false;
        }
        let count = num_items as usize;
        if count > MAX_ANIM_NAMES {
            return false;
        }
        const ENTRY_SIZE: usize = 4 + ANIM_NAME_BUF_LEN;
        let Some(needed) = count.checked_mul(ENTRY_SIZE).and_then(|n| n.checked_add(8)) else {
            return false;
        };
        if data.len() < needed {
            return false;
        }
        let mut staged = Vec::new();
        if staged.try_reserve_exact(count).is_err() {
            return false;
        }
        let mut pos = 8usize;
        for _ in 0..count {
            let id = i32::from_le_bytes([data[pos], data[pos + 1], data[pos + 2], data[pos + 3]]);
            let name_bytes = &data[pos + 4..pos + 4 + ANIM_NAME_BUF_LEN];
            staged.push(CutsceneAnimName::from_parts(id, name_bytes));
            pos += ENTRY_SIZE;
        }
        self.items = staged;
        self.last_id = new_last_id;
        true
    }
}

/// Cutscene animation `.tck` track (`C_recorder.h`: `S_cutscene_tck`).
#[derive(Debug, Clone, Default)]
pub struct CutsceneTck {
    pub length: u32,
    pub key_time: i32,
    pub start_pos: Vec3,
    pub end_pos: Vec3,
    pub positions: Vec<Vec3>,
    pub directions: Vec<Vec3>,
    pub has_directions: bool,
}

impl CutsceneTck {
    /// Port of `S_cutscene_tck::~S_cutscene_tck` (Game.exe RVA `0x19c2c0`).
    pub fn destroy(&mut self) {
        self.directions.clear();
        self.positions.clear();
        self.length = 0;
        self.key_time = 0;
        self.has_directions = false;
    }
}

/// Cutscene animation entry (`C_recorder.h`: `S_cutscene_anim`).
#[derive(Debug, Clone, Default)]
pub struct CutsceneAnim {
    pub anim_set_id: Option<u32>,
    pub tck: CutsceneTck,
}

impl CutsceneAnim {
    /// Port of `S_cutscene_anim::~S_cutscene_anim` (Game.exe RVA `0x19c550`).
    pub fn destroy(&mut self) {
        self.tck.destroy();
        self.anim_set_id = None;
    }
}

// ---------------------------------------------------------------------------
// 6. `C_seagull` & `C_blood` (`C_recorder.cpp`, `C_blood.cpp`)
// ---------------------------------------------------------------------------

/// One seagull of the flock (`C_recorder.h`: `S_seagull`).
#[derive(Debug, Clone)]
pub struct SeagullUnit {
    pub world_pos: Vec3,
    pub state: i32,
    pub dir: Vec3,
    pub target: Vec3,
    pub turn_time: f32,
    pub next_dir: Vec3,
    pub unknown_30: Vec3,
    pub unknown_48: Vec3,
    pub unknown_58: i32,
}

impl Default for SeagullUnit {
    fn default() -> Self {
        Self {
            world_pos: Vec3::zero(),
            state: SEAGULL_FLYING,
            dir: Vec3::zero(),
            target: Vec3::zero(),
            turn_time: 1.0,
            next_dir: Vec3::zero(),
            unknown_30: Vec3::new(1.0, 0.0, 0.0),
            unknown_48: Vec3::new(0.0, 0.0, 1.0),
            unknown_58: 0,
        }
    }
}

/// Flock of seagulls actor (`C_recorder.h`: `C_seagull`).
#[derive(Debug, Clone)]
pub struct SeagullFlock {
    pub actor_type: i32,
    pub matrix: Mat4,
    pub bbox: BBox,
    pub gulls: Vec<SeagullUnit>,
    pub planes: Vec<Plane>,
    pub num_planes: u32,
    /// Safe capture of the value `C_seagull::Hit` attempted to write through
    /// its past-the-end loop pointer (`g->unknown_58 = 2000` in original C++).
    pub last_hit_sentinel_timer: i32,
    pub destroyed: bool,
}

impl Default for SeagullFlock {
    fn default() -> Self {
        Self::new()
    }
}

impl SeagullFlock {
    /// Port of `C_seagull::C_seagull` (Game.exe RVA `0x19e7e0`).
    pub fn new() -> Self {
        Self {
            actor_type: ACTOR_SEAGULL,
            matrix: Mat4::identity(),
            bbox: BBox::default(),
            gulls: Vec::new(),
            planes: vec![Plane::default(); SEAGULL_MAX_PLANES],
            num_planes: 0,
            last_hit_sentinel_timer: 0,
            destroyed: false,
        }
    }

    /// Port of `C_seagull::~C_seagull` (Game.exe RVA `0x19e850`).
    pub fn destroy(&mut self) {
        self.gulls.clear();
        self.num_planes = 0;
        self.destroyed = true;
    }

    /// Port of `C_seagull::scalar deleting destructor` (Game.exe RVA `0x19e830`).
    pub fn scalar_deleting_destroy(&mut self, flags: u32) -> bool {
        self.destroy();
        (flags & 1) != 0
    }

    /// Port of `C_seagull::Hit` (Game.exe RVA `0x19f770`).
    ///
    /// On `HIT_SHOT`, finds the active (`state != SEAGULL_STATE_0`) seagull
    /// nearest to the shot line `(origin = v2, dir = v1)` strictly within
    /// distance `1.0`, transitions it to `SEAGULL_FALLING`, and returns `true`.
    /// Original C++ wrote `2000` through the exhausted loop pointer past the
    /// end of `gulls`; here we safely record `2000` in `last_hit_sentinel_timer`
    /// without out-of-bounds memory access.
    pub fn hit(&mut self, hit_type: i32, dir: Vec3, origin: Vec3) -> bool {
        if hit_type != HIT_SHOT {
            return false;
        }
        if !dir.is_finite() || !origin.is_finite() {
            return false;
        }
        let mut best = 1.0f32;
        let mut hit_idx: Option<usize> = None;
        for (idx, gull) in self.gulls.iter().enumerate() {
            if gull.state != SEAGULL_STATE_0 {
                if let Some(dist) = gull.world_pos.distance_to_line_checked(origin, dir) {
                    if dist < best {
                        best = dist;
                        hit_idx = Some(idx);
                    }
                }
            }
        }
        if let Some(idx) = hit_idx {
            self.gulls[idx].state = SEAGULL_FALLING;
            self.last_hit_sentinel_timer = 2000;
            return true;
        }
        false
    }
}

/// Falling blood drop (`C_blood.cpp`: `C_blood`).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct BloodDrop {
    pub pos: Vec3,
    pub dir: Vec3,
    pub size: f32,
    pub texture: i32,
    pub grow: bool,
}

impl BloodDrop {
    /// Port of `C_blood::C_blood` (Game.exe RVA `0x205560`).
    ///
    /// In Game.exe the empty constructor (`mov eax, ecx; ret`) was COMDAT-folded
    /// at `0x605560`; in safe Rust this constructs a zero-initialized `BloodDrop`.
    pub const fn new() -> Self {
        Self {
            pos: Vec3::zero(),
            dir: Vec3::zero(),
            size: 0.0,
            texture: 0,
            grow: false,
        }
    }
}

// ---------------------------------------------------------------------------
// 7. Random Morph Sets (`C_rmorf.cpp`/`.h`) & `fstring`
// ---------------------------------------------------------------------------

/// Visual metadata resolved from the scene during `RMRF_S_SETREF::LoadRAWSet`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RmorfVisualInfo {
    pub name: String,
    pub num_levels: u32,
    pub num_regions: u32,
}

/// A random morph visual set node (`C_rmorf.cpp`: `RMRF_S_SETREF`).
#[derive(Debug, Clone)]
pub struct RmorfSetRef {
    pub count: i32,
    pub visuals: Vec<Option<RmorfVisualInfo>>,
    pub next: Option<Box<RmorfSetRef>>,
    pub num_levels: u32,
    pub num_regions: u32,
    pub time: u32,
    pub period: u32,
    pub weights: [[f32; RMORF_MAX_LEVELS]; RMORF_MAX_REGIONS],
    pub deltas: [[f32; RMORF_MAX_LEVELS]; RMORF_MAX_REGIONS],
    pub mode: u32,
    pub period_base: u32,
    pub period_rand: u32,
    pub count_base: u32,
    pub count_rand: u32,
}

impl RmorfSetRef {
    /// Constructs a new set node prepended ahead of `next`, with level 0 of
    /// every region initialized to weight `1.0` (`RMRF_S_SETREF(next)`).
    pub fn with_next(next: Option<Box<RmorfSetRef>>) -> Self {
        let mut weights = [[0.0f32; RMORF_MAX_LEVELS]; RMORF_MAX_REGIONS];
        let deltas = [[0.0f32; RMORF_MAX_LEVELS]; RMORF_MAX_REGIONS];
        for row in &mut weights {
            row[0] = 1.0;
        }
        Self {
            count: 0,
            visuals: Vec::new(),
            next,
            num_levels: 0,
            num_regions: 0,
            time: 0,
            period: 0,
            weights,
            deltas,
            mode: 0,
            period_base: 1000,
            period_rand: 1,
            count_base: 1,
            count_rand: 1,
        }
    }

    /// Port of `RMRF_S_SETREF::LoadRAWSet` (Game.exe RVA `0x990d0`).
    ///
    /// Parses one raw morph set from `data` (6 little-endian dwords followed by
    /// `count` NUL-terminated visual names), resolves visuals via `find_visual`,
    /// sets `num_levels` from visual 0 and `num_regions` to the maximum across
    /// all visuals, prepends the new set onto `list`, and returns the number of
    /// bytes consumed. On malformed input returns `None` without modifying `list`.
    pub fn load_raw_set<F>(
        list: &mut Option<Box<RmorfSetRef>>,
        data: &[u8],
        mut find_visual: F,
    ) -> Option<usize>
    where
        F: FnMut(&str) -> Option<RmorfVisualInfo>,
    {
        if data.len() < 24 {
            return None;
        }
        let count = i32::from_le_bytes([data[0], data[1], data[2], data[3]]);
        if count < 0 {
            return None;
        }
        let mode = u32::from_le_bytes([data[4], data[5], data[6], data[7]]);
        let period_base = u32::from_le_bytes([data[8], data[9], data[10], data[11]]);
        let period_rand = u32::from_le_bytes([data[12], data[13], data[14], data[15]]);
        let count_base = u32::from_le_bytes([data[16], data[17], data[18], data[19]]);
        let count_rand = u32::from_le_bytes([data[20], data[21], data[22], data[23]]);

        let mut offset = 24usize;
        let mut visuals = Vec::new();
        let mut num_levels = 0u32;
        let mut num_regions = 0u32;

        if count >= 1 {
            let n = count as usize;
            if n > MAX_RMORF_VISUALS || data.len().saturating_sub(offset) < n {
                return None;
            }
            visuals.try_reserve_exact(n).ok()?;
            for _ in 0..n {
                let tail = data.get(offset..)?;
                let nul_rel = tail.iter().position(|&b| b == 0)?;
                let name = String::from_utf8_lossy(&tail[..nul_rel]);
                let found = find_visual(&name);
                visuals.push(found);
                offset = offset.checked_add(nul_rel)?.checked_add(1)?;
            }
            if let Some(first) = &visuals[0] {
                num_levels = first.num_levels.min(RMORF_MAX_LEVELS as u32);
                num_regions = first.num_regions.min(RMORF_MAX_REGIONS as u32);
            }
            for vis in visuals.iter().skip(1).flatten() {
                let regs = vis.num_regions.min(RMORF_MAX_REGIONS as u32);
                if num_regions < regs {
                    num_regions = regs;
                }
            }
        }

        let prev = list.take();
        let mut node = RmorfSetRef::with_next(prev);
        node.count = count;
        node.mode = mode;
        node.period_base = period_base;
        node.period_rand = period_rand;
        node.count_base = count_base;
        node.count_rand = count_rand;
        node.visuals = visuals;
        node.num_levels = num_levels;
        node.num_regions = num_regions;
        *list = Some(Box::new(node));
        Some(offset)
    }

    /// Port of `RMRF_S_SETREF::scalar deleting destructor` (Game.exe RVA `0x992e0`).
    ///
    /// Iteratively clears `visuals`, zeroes `count`, and dismantles the `next`
    /// chain. Returns `true` if `flags & 1 != 0`.
    pub fn scalar_deleting_destroy(&mut self, flags: u32) -> bool {
        self.visuals.clear();
        self.count = 0;
        let mut cursor = self.next.take();
        while let Some(mut node) = cursor {
            node.visuals.clear();
            node.count = 0;
            cursor = node.next.take();
        }
        (flags & 1) != 0
    }
}

impl Drop for RmorfSetRef {
    fn drop(&mut self) {
        let mut cursor = self.next.take();
        while let Some(mut node) = cursor {
            cursor = node.next.take();
        }
    }
}

/// Random morph controller (`C_rmorf.h`: `C_rmorf`).
#[derive(Debug, Default)]
pub struct Rmorf {
    pub sets: Option<Box<RmorfSetRef>>,
}

impl Rmorf {
    pub const fn new() -> Self {
        Self { sets: None }
    }

    /// Port of `C_rmorf::~C_rmorf` (Game.exe RVA `0x99290`).
    ///
    /// Destroys the linked list of sets if present and clears `self.sets = None`.
    pub fn destroy(&mut self) {
        if let Some(mut head) = self.sets.take() {
            head.scalar_deleting_destroy(1);
        }
        self.sets = None;
    }
}

impl Drop for Rmorf {
    fn drop(&mut self) {
        self.destroy();
    }
}

/// Argument variant for `FString::format`.
#[derive(Debug, Clone)]
pub enum FormatArg<'a> {
    Str(&'a str),
    Int(i64),
    Uint(u64),
    Float(f64),
}

/// Formatted string helper (`C_rmorf.cpp`: `fstring`, capped at 999 bytes).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct FString {
    value: String,
}

impl FString {
    pub fn as_str(&self) -> &str {
        &self.value
    }

    /// Port of `fstring::fstring(const char *format, ...)` (Game.exe RVA `0x99450`).
    ///
    /// Formats `fmt` using C `sprintf`-style specifiers (`%s`, `%d`/`%i`, `%u`,
    /// `%x`/`%X`, `%f`, `%%`, with optional width / zero-pad / `.precision`),
    /// UTF-8 safely truncated to at most `FSTRING_MAX_LEN` (999) bytes.
    pub fn format(fmt: &str, args: &[FormatArg<'_>]) -> Self {
        let mut out = String::new();
        let bytes = fmt.as_bytes();
        let mut i = 0usize;
        let mut arg_idx = 0usize;

        while i < bytes.len() && out.len() < FSTRING_MAX_LEN {
            if bytes[i] != b'%' {
                let start = i;
                while i < bytes.len() && bytes[i] != b'%' {
                    i += 1;
                }
                push_utf8_capped(&mut out, &fmt[start..i], FSTRING_MAX_LEN);
                continue;
            }
            i += 1;
            if i >= bytes.len() {
                break;
            }
            if bytes[i] == b'%' {
                push_utf8_capped(&mut out, "%", FSTRING_MAX_LEN);
                i += 1;
                continue;
            }
            let mut zero_pad = false;
            if bytes[i] == b'0' {
                zero_pad = true;
                i += 1;
            }
            let mut width = 0usize;
            while i < bytes.len() && bytes[i].is_ascii_digit() {
                width = width
                    .saturating_mul(10)
                    .saturating_add((bytes[i] - b'0') as usize)
                    .min(FSTRING_MAX_LEN);
                i += 1;
            }
            let mut precision: Option<usize> = None;
            if i < bytes.len() && bytes[i] == b'.' {
                i += 1;
                let mut p = 0usize;
                while i < bytes.len() && bytes[i].is_ascii_digit() {
                    p = p
                        .saturating_mul(10)
                        .saturating_add((bytes[i] - b'0') as usize)
                        .min(32);
                    i += 1;
                }
                precision = Some(p);
            }
            if i >= bytes.len() {
                break;
            }
            let Some(spec_ch) = fmt[i..].chars().next() else {
                break;
            };
            i += spec_ch.len_utf8();
            let piece = match args.get(arg_idx) {
                Some(arg) => {
                    arg_idx = arg_idx.saturating_add(1);
                    format_one_arg(spec_ch, arg, width, zero_pad, precision)
                }
                None => String::new(),
            };
            push_utf8_capped(&mut out, &piece, FSTRING_MAX_LEN);
        }

        Self { value: out }
    }
}

fn format_one_arg(
    spec: char,
    arg: &FormatArg<'_>,
    width: usize,
    zero_pad: bool,
    precision: Option<usize>,
) -> String {
    let raw = match (spec, arg) {
        ('s', FormatArg::Str(s)) => {
            if let Some(p) = precision {
                truncate_utf8(s, p).to_string()
            } else {
                (*s).to_string()
            }
        }
        ('d' | 'i', FormatArg::Int(v)) => v.to_string(),
        ('d' | 'i', FormatArg::Uint(v)) => (*v as i64).to_string(),
        ('u', FormatArg::Uint(v)) => v.to_string(),
        ('u', FormatArg::Int(v)) => (*v as u64).to_string(),
        ('x', FormatArg::Uint(v)) => format!("{v:x}"),
        ('x', FormatArg::Int(v)) => format!("{:x}", *v as u64),
        ('X', FormatArg::Uint(v)) => format!("{v:X}"),
        ('X', FormatArg::Int(v)) => format!("{:X}", *v as u64),
        ('f', FormatArg::Float(v)) => {
            let clean = if v.is_finite() { *v } else { 0.0 };
            let p = precision.unwrap_or(6);
            format!("{clean:.p$}")
        }
        (_, FormatArg::Str(s)) => (*s).to_string(),
        (_, FormatArg::Int(v)) => v.to_string(),
        (_, FormatArg::Uint(v)) => v.to_string(),
        (_, FormatArg::Float(v)) => {
            let clean = if v.is_finite() { *v } else { 0.0 };
            format!("{clean:.6}")
        }
    };
    if raw.len() >= width {
        return raw;
    }
    let pad = width - raw.len();
    let pad_ch = if zero_pad && spec != 's' { '0' } else { ' ' };
    let mut padded = String::with_capacity(width);
    if pad_ch == '0' && raw.starts_with('-') {
        padded.push('-');
        for _ in 0..pad {
            padded.push('0');
        }
        padded.push_str(&raw[1..]);
    } else {
        for _ in 0..pad {
            padded.push(pad_ch);
        }
        padded.push_str(&raw);
    }
    padded
}

fn truncate_utf8(s: &str, max_bytes: usize) -> &str {
    if s.len() <= max_bytes {
        return s;
    }
    let mut end = max_bytes;
    while end > 0 && !s.is_char_boundary(end) {
        end -= 1;
    }
    &s[..end]
}

fn push_utf8_capped(dst: &mut String, src: &str, cap: usize) {
    let remaining = cap.saturating_sub(dst.len());
    if remaining == 0 {
        return;
    }
    dst.push_str(truncate_utf8(src, remaining));
}

// ---------------------------------------------------------------------------
// 8. Texture Shift (`tshift.cpp` / `tshift.h`)
// ---------------------------------------------------------------------------

/// UV offset state on an `I3D_mesh_object`.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct MeshUvOffsets {
    pub u_ofs: f32,
    pub v_ofs: f32,
    pub env_u_ofs: f32,
    pub env_v_ofs: f32,
}

/// One animated texture shift element (`tshift.h`: `S_tshift_elem`).
#[derive(Debug, Clone, PartialEq)]
pub struct TShiftElem {
    pub frame_name: String,
    pub u_speed: f32,
    pub v_speed: f32,
    pub u: f32,
    pub v: f32,
    pub flags: u16,
    pub mesh: MeshUvOffsets,
}

impl TShiftElem {
    pub fn init(frame_name: String, u_speed: f32, v_speed: f32, flags: u16) -> Self {
        Self {
            frame_name,
            u_speed: if u_speed.is_finite() { u_speed } else { 0.0 },
            v_speed: if v_speed.is_finite() { v_speed } else { 0.0 },
            u: 0.0,
            v: 0.0,
            flags,
            mesh: MeshUvOffsets::default(),
        }
    }

    /// Advances UV shift by `t` seconds (`S_tshift_elem::Tick`).
    pub fn tick(&mut self, t: f32) {
        if !t.is_finite() {
            return;
        }
        self.u = wrap_uv(self.u, t * self.u_speed);
        self.v = wrap_uv(self.v, t * self.v_speed);
        if (self.flags & TSHIFT_TEXTURE) != 0 {
            self.mesh.u_ofs = self.u;
            self.mesh.v_ofs = self.v;
        }
        if (self.flags & TSHIFT_ENVIRONMENT) != 0 {
            self.mesh.env_u_ofs = self.u;
            self.mesh.env_v_ofs = self.v;
        }
    }
}

fn wrap_uv(cur: f32, delta: f32) -> f32 {
    let base = if cur.is_finite() { cur } else { 0.0 };
    if !delta.is_finite() {
        return base;
    }
    let next = base + delta;
    let wrapped = if next.is_finite() {
        next
    } else {
        base.fract() + delta.fract()
    };
    if wrapped > 1.0 {
        wrapped - wrapped.floor()
    } else if wrapped < -1.0 {
        wrapped - wrapped.ceil()
    } else {
        wrapped
    }
}

/// Mission texture shift controller (`tshift.h`: `C_tshift`).
#[derive(Debug, Clone, Default)]
pub struct TextureShiftManager {
    pub elems: Vec<TShiftElem>,
}

impl TextureShiftManager {
    pub const fn new() -> Self {
        Self { elems: Vec::new() }
    }

    pub fn add(&mut self, elem: TShiftElem) {
        self.elems.push(elem);
    }

    /// Port of `C_tshift::Tick` (Game.exe RVA `0x160510`).
    ///
    /// Converts `time_ms` to seconds (`time_ms * 0.001`) and ticks every
    /// element in reverse order.
    pub fn tick(&mut self, time_ms: u32) {
        let t = (time_ms as f32) * 0.001;
        for elem in self.elems.iter_mut().rev() {
            elem.tick(t);
        }
    }
}

// ---------------------------------------------------------------------------
// 9. City Base-Block Cache Destructors (`m_cache.h`, `game.h`)
// ---------------------------------------------------------------------------

/// One placed model inside a city base block (`m_cache.h`: `S_cache_model_inbb`).
#[derive(Debug, Clone, Default)]
pub struct CacheModelInBlock {
    pub block: u16,
    pub model: u16,
    pub instance: u16,
    pub pos: Vec3,
    pub rot: Quat,
    pub scale: Vec3,
    pub unknown_30: u32,
    pub visible: bool,
    pub visual_scale: Vec3,
}

/// One instance of a cached model set (`m_cache.h`: `S_cache_model_one`).
#[derive(Debug, Clone, Default)]
pub struct CacheModelOne {
    pub frame_id: Option<u32>,
    pub used: bool,
}

/// Cached model set (`m_cache.h`: `S_cache_model_set`, folded at `0x2090` with
/// `C_game::S_RoadBlock::~S_RoadBlock`).
#[derive(Debug, Clone, Default)]
pub struct CacheModelSet {
    pub name: Option<String>,
    pub instances: Vec<CacheModelOne>,
    pub destroyed: bool,
}

impl CacheModelSet {
    /// Port of `S_cache_model_set::~S_cache_model_set` (Game.exe RVA `0x2090`).
    pub fn destroy(&mut self) {
        self.instances.clear();
        self.destroyed = true;
    }
}

/// City base block (`m_cache.h`: `S_cache_base_block`).
#[derive(Debug, Clone, Default)]
pub struct CacheBaseBlock {
    pub frame_id: Option<u32>,
    pub active: bool,
    pub visuals: Vec<u32>,
    pub pos: Vec2,
    pub radius: f32,
    pub points: [Vec2; 4],
    pub dirs: [Vec2; 4],
    pub models: Vec<CacheModelInBlock>,
    pub destroyed: bool,
}

impl CacheBaseBlock {
    /// Port of `S_cache_base_block::~S_cache_base_block` (Game.exe RVA `0x1c70`).
    ///
    /// Destroys member vectors (`models`, then `visuals` in reverse declaration
    /// order) and clears block state.
    pub fn destroy(&mut self) {
        self.models.clear();
        self.visuals.clear();
        self.frame_id = None;
        self.active = false;
        self.destroyed = true;
    }
}

// ---------------------------------------------------------------------------
// 10. Mission (`Mission.h` / `Mission.cpp`): GetGame, GetOptions, OpenBin
// ---------------------------------------------------------------------------

/// Mission video/audio options (`Mission.h`: `S_mission_options`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MissionOptions {
    pub level_of_detail: f32,
    pub draw_distance: f32,
    pub far_range: f32,
    pub game_effects: i32,
    pub game_sounds: i32,
    pub shadows: i32,
    pub particles: i32,
}

impl Default for MissionOptions {
    fn default() -> Self {
        Self {
            level_of_detail: 1.0,
            draw_distance: 1.0,
            far_range: 250.0,
            game_effects: 2,
            game_sounds: 2,
            shadows: 3,
            particles: 2,
        }
    }
}

/// Lightweight handle representing the mission's `C_game` owner.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MissionGame {
    pub id: u32,
}

/// Scene camera state updated by `C_mission::OpenBin`.
#[derive(Debug, Clone, PartialEq)]
pub struct SceneCamera {
    pub name: String,
    pub pos: Vec3,
    pub dir: Vec3,
    pub roll: f32,
    pub near_range: f32,
    pub far_range: f32,
    pub fov: f32,
    pub orthogonal: bool,
    pub ortho_scale: f32,
}

/// Light configuration parsed from `CT_LIGHT`.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct LightProps {
    pub light_type: u32,
    pub diffuse: Vec3,
    pub diffuse_power: f32,
    pub cone_inner: f32,
    pub cone_outer: f32,
    pub range_near: f32,
    pub range_far: f32,
    pub mode: u32,
    pub sectors: Vec<String>,
}

/// Sound configuration parsed from `CT_SOUND`.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct SoundProps {
    pub file_name: String,
    pub sound_type: u32,
    pub volume: f32,
    pub out_vol: f32,
    pub cone_inner: f32,
    pub cone_outer: f32,
    pub range_near: f32,
    pub range_far: f32,
    pub range_mid: f32,
    pub range_mid_vol: f32,
    pub looped: bool,
    pub frequency: f32,
    pub sectors: Vec<String>,
    pub areas: Vec<String>,
}

/// Lens flare configuration parsed from `CT_LENSFLARE`.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct LensFlareProps {
    pub size: f32,
    pub intensity: f32,
    pub test_interval: u32,
    pub fade_in: f32,
    pub fade_out: f32,
    pub range: f32,
}

/// Sector sound data entry parsed from `CT_SECTOR_SOUND_DATA`/`2`.
#[derive(Debug, Clone, PartialEq)]
pub enum SectorSoundDatum {
    Scalar(u32),
    Pan(Vec3),
}

/// Frame record inside `MissionScene`.
#[derive(Debug, Clone, PartialEq)]
pub struct SceneFrame {
    pub name: String,
    pub frame_type: i32,
    pub visual_type: u32,
    pub parent: Option<String>,
    pub pos: Vec3,
    pub rot: Quat,
    pub scale: Vec3,
    pub on: bool,
    pub has_mesh: bool,
    pub has_anim_set: bool,
    pub sector_assigned: bool,
    pub model_file: Option<String>,
    pub dummy_bbox: Option<BBox>,
    pub light: Option<LightProps>,
    pub sound: Option<SoundProps>,
    pub lensflare: Option<LensFlareProps>,
    pub lightmap_bytes: Vec<u8>,
    pub occluder_verts: Vec<Vec3>,
    pub occluder_faces: Vec<u16>,
    pub area_verts: Vec<Vec3>,
    pub area_faces: Vec<u16>,
    pub sector_sound_data: BTreeMap<u16, SectorSoundDatum>,
    pub sector_lights: Vec<String>,
    pub sector_sounds: Vec<String>,
    pub area_sounds: Vec<String>,
    pub actor_index: Option<usize>,
}

impl SceneFrame {
    pub fn new(name: String, frame_type: i32, visual_type: u32) -> Self {
        Self {
            name,
            frame_type,
            visual_type,
            parent: None,
            pos: Vec3::zero(),
            rot: Quat::identity(),
            scale: Vec3::new(1.0, 1.0, 1.0),
            on: true,
            has_mesh: frame_type == FRAME_VISUAL
                && (visual_type == I3D_VISUAL_OBJECT || visual_type == I3D_VISUAL_LIT_OBJECT),
            has_anim_set: false,
            sector_assigned: false,
            model_file: None,
            dummy_bbox: None,
            light: None,
            sound: None,
            lensflare: None,
            lightmap_bytes: Vec::new(),
            occluder_verts: Vec::new(),
            occluder_faces: Vec::new(),
            area_verts: Vec::new(),
            area_faces: Vec::new(),
            sector_sound_data: BTreeMap::new(),
            sector_lights: Vec::new(),
            sector_sounds: Vec::new(),
            area_sounds: Vec::new(),
            actor_index: None,
        }
    }
}

/// Actor record loaded from `CT_ACTORS`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MissionActorRecord {
    pub frame_name: String,
    pub actor_type: i32,
    pub payload: Vec<u8>,
}

/// Scene container populated by `Mission::open_bin`.
#[derive(Debug, Clone, Default)]
pub struct MissionScene {
    pub camera: Option<SceneCamera>,
    pub bg_color: Vec3,
    pub backdrop_near: f32,
    pub backdrop_far: f32,
    pub frames: BTreeMap<String, SceneFrame>,
    pub weather_params: Vec<(i32, u32)>,
    pub weather_dummies: Vec<String>,
}

/// Mission container (`Mission.h`: `C_mission`).
#[derive(Debug, Clone, Default)]
pub struct Mission {
    pub unknown_0: i32,
    pub unknown_4: i32,
    pub version: i16,
    pub version_minor: i16,
    pub scene: MissionScene,
    pub anim_models: Vec<String>,
    pub game: Option<MissionGame>,
    pub tshift: TextureShiftManager,
    pub web_data: Vec<u8>,
    pub roads_data: Vec<u8>,
    pub actors: Vec<MissionActorRecord>,
    pub programs: Vec<Vec<u8>>,
    pub options: MissionOptions,
}

impl Mission {
    pub fn new() -> Self {
        Self::default()
    }

    /// Port of `C_mission::GetGame` (Game.exe RVA `0x7ae50`).
    pub fn get_game(&self) -> Option<&MissionGame> {
        self.game.as_ref()
    }

    /// Port of `C_mission::GetOptions` (Game.exe RVA `0x7aec0`).
    pub fn get_options(&mut self) -> &mut MissionOptions {
        &mut self.options
    }

    /// Port of `C_mission::OpenBin` (Game.exe RVA `0x141030`).
    ///
    /// Parses a `scene2.bin` chunk stream into `self.scene`, `self.tshift`,
    /// `self.actors`, `self.web_data`, `self.roads_data`, `self.programs`, and
    /// `self.options`. Returns `OPENBIN_NOFILE` (3) when `bin_data` is `None`,
    /// `OPENBIN_CORRUPTED` (1) on malformed/truncated chunks, and `OPENBIN_OK` (0)
    /// on success.
    pub fn open_bin(&mut self, bin_data: Option<&[u8]>, _flags: u32) -> i32 {
        let Some(bytes) = bin_data else {
            return OPENBIN_NOFILE;
        };

        let mut staged = self.clone();
        let ret = staged.open_bin_staged(bytes);
        if ret == OPENBIN_OK {
            *self = staged;
        }
        ret
    }

    fn open_bin_staged(&mut self, bytes: &[u8]) -> i32 {
        let mut reader = ChunkReader::new(bytes);

        // Ensure default sectors exist in the frame map as in OpenBin.
        for sector_name in ["Primary sector", "Backdrop sector", "Omni sector"] {
            self.scene
                .frames
                .entry(sector_name.to_string())
                .or_insert_with(|| SceneFrame::new(sector_name.to_string(), FRAME_SECTOR, 0));
        }

        // Initialize or reset the active camera.
        if self.scene.camera.is_none() {
            self.scene.camera = Some(SceneCamera {
                name: "GameCamera".to_string(),
                pos: Vec3::new(10.0, 5.0, 10.0),
                dir: Vec3::new(-1.0, -0.1, -1.0),
                roll: 0.0,
                near_range: 0.05,
                far_range: 250.0,
                fov: PI * 0.5,
                orthogonal: false,
                ortho_scale: 1.0,
            });
            self.options.far_range = 250.0;
        }
        if let Some(cam) = self.scene.camera.as_mut() {
            cam.orthogonal = false;
            cam.near_range = 0.05;
            cam.far_range = 250.0;
            cam.fov = PI * 0.5;
        }
        self.options.far_range = 250.0;

        let mut pending_sectors: Vec<(String, i32, String)> = Vec::new();
        let mut pending_areas: Vec<(String, String)> = Vec::new();
        let mut version: i16 = 0;
        let mut version_minor: i16 = 0;
        let mut chunk_budget = MAX_CHUNKS;

        let Some(root_type) = reader.rascend() else {
            return OPENBIN_CORRUPTED;
        };

        if root_type == CT_SCENE {
            while reader.remaining() > 0 {
                if !consume_budget(&mut chunk_budget) {
                    return OPENBIN_CORRUPTED;
                }
                let Some(ctype) = reader.rascend() else {
                    return OPENBIN_CORRUPTED;
                };
                match ctype {
                    CT_VERSION => {
                        let Some(v1) = reader.read_i16() else {
                            return OPENBIN_CORRUPTED;
                        };
                        let Some(v2) = reader.read_i16() else {
                            return OPENBIN_CORRUPTED;
                        };
                        version = v1;
                        version_minor = v2;
                        self.version = version;
                        self.version_minor = version_minor;
                    }
                    CT_MISSION_DATA => {
                        let Some(u0) = reader.read_i32() else {
                            return OPENBIN_CORRUPTED;
                        };
                        let Some(u4) = reader.read_i32() else {
                            return OPENBIN_CORRUPTED;
                        };
                        self.unknown_0 = u0;
                        self.unknown_4 = u4;
                    }
                    CT_BG_COLOR => {
                        let Some(_color) = reader.read_vec3() else {
                            return OPENBIN_CORRUPTED;
                        };
                        // Original intentionally overrides bg_color to black.
                        self.scene.bg_color = Vec3::zero();
                    }
                    CT_CAMERA_FOV => {
                        let Some(value) = reader.read_f32_finite() else {
                            return OPENBIN_CORRUPTED;
                        };
                        if let Some(cam) = self.scene.camera.as_mut() {
                            cam.fov = value;
                        }
                    }
                    CT_CAMERA_RANGE => {
                        let Some(value) = reader.read_f32_finite() else {
                            return OPENBIN_CORRUPTED;
                        };
                        if let Some(cam) = self.scene.camera.as_mut() {
                            cam.near_range = 0.05;
                            cam.far_range = value;
                        }
                        self.options.far_range = value;
                    }
                    CT_CAMERA_ORTHO_SCALE => {
                        let Some(value) = reader.read_f32_finite() else {
                            return OPENBIN_CORRUPTED;
                        };
                        if let Some(cam) = self.scene.camera.as_mut() {
                            cam.ortho_scale = value;
                        }
                    }
                    CT_CAMERA_ORTHOGONAL => {
                        if let Some(cam) = self.scene.camera.as_mut() {
                            cam.orthogonal = true;
                        }
                    }
                    CT_BACKDROP_RANGE => {
                        let Some(near) = reader.read_f32_finite() else {
                            return OPENBIN_CORRUPTED;
                        };
                        let Some(mut far) = reader.read_f32_finite() else {
                            return OPENBIN_CORRUPTED;
                        };
                        if far < 3000.0 {
                            far = 3000.0;
                        }
                        self.scene.backdrop_near = near;
                        self.scene.backdrop_far = far;
                    }
                    CT_OBJECTS => {
                        if !self.parse_objects_chunk(
                            &mut reader,
                            version,
                            version_minor,
                            &mut pending_sectors,
                            &mut pending_areas,
                            &mut chunk_budget,
                        ) {
                            return OPENBIN_CORRUPTED;
                        }
                    }
                    CT_TSHIFTS => {
                        if !self.parse_tshifts_chunk(&mut reader, &mut chunk_budget) {
                            return OPENBIN_CORRUPTED;
                        }
                    }
                    CT_ACTORS => {
                        if !self.parse_actors_chunk(&mut reader, &mut chunk_budget) {
                            return OPENBIN_CORRUPTED;
                        }
                    }
                    CT_WEATHER_PARAMS => {
                        while reader.remaining() >= 8 {
                            if !consume_budget(&mut chunk_budget) {
                                return OPENBIN_CORRUPTED;
                            }
                            let Some(param) = reader.read_i32() else {
                                return OPENBIN_CORRUPTED;
                            };
                            let Some(val) = reader.read_u32() else {
                                return OPENBIN_CORRUPTED;
                            };
                            self.scene.weather_params.push((param, val));
                        }
                    }
                    CT_WEATHER_DUMMIES => {
                        let Some(count) = reader.read_i32() else {
                            return OPENBIN_CORRUPTED;
                        };
                        if count < 0 || (count as usize) > MAX_CHUNKS {
                            return OPENBIN_CORRUPTED;
                        }
                        for _ in 0..(count as usize) {
                            if !consume_budget(&mut chunk_budget) {
                                return OPENBIN_CORRUPTED;
                            }
                            let Some(len) = reader.read_i32() else {
                                return OPENBIN_CORRUPTED;
                            };
                            if len < 0 {
                                return OPENBIN_CORRUPTED;
                            }
                            if len == 0 {
                                continue;
                            }
                            let Some(raw) = reader.read_bytes(len as usize) else {
                                return OPENBIN_CORRUPTED;
                            };
                            let end = c_strlen(raw);
                            let name = String::from_utf8_lossy(&raw[..end]).into_owned();
                            if self
                                .scene
                                .frames
                                .get(&name)
                                .is_some_and(|f| f.frame_type == FRAME_DUMMY)
                            {
                                self.scene.weather_dummies.push(name);
                            }
                        }
                    }
                    CT_WEB => {
                        let rem = reader.remaining();
                        if let Some(raw) = reader.read_bytes(rem) {
                            self.web_data = raw.to_vec();
                        }
                    }
                    CT_ROADS => {
                        let rem = reader.remaining();
                        if let Some(raw) = reader.read_bytes(rem) {
                            self.roads_data = raw.to_vec();
                        }
                    }
                    CT_SCRIPTS => {
                        while reader.remaining() > 0 {
                            if !consume_budget(&mut chunk_budget) {
                                return OPENBIN_CORRUPTED;
                            }
                            let Some(stype) = reader.rascend() else {
                                return OPENBIN_CORRUPTED;
                            };
                            if stype == CT_SCRIPT {
                                let rem = reader.remaining();
                                let Some(raw) = reader.read_bytes(rem) else {
                                    return OPENBIN_CORRUPTED;
                                };
                                self.programs.push(raw.to_vec());
                            }
                            reader.descend();
                        }
                    }
                    _ => {}
                }
                reader.descend();
            }
        }
        reader.descend();

        // Resolve deferred light/sound -> sector and sound -> area links in reverse order.
        for (frm_name, frm_type, sct_name) in pending_sectors.into_iter().rev() {
            if let Some(sct) = self.scene.frames.get_mut(&sct_name) {
                if sct.frame_type == FRAME_SECTOR {
                    if frm_type == FRAME_LIGHT {
                        sct.sector_lights.push(frm_name.clone());
                    } else if frm_type == FRAME_SOUND {
                        sct.sector_sounds.push(frm_name.clone());
                    }
                }
            }
        }
        for (frm_name, area_name) in pending_areas.into_iter().rev() {
            if let Some(area) = self.scene.frames.get_mut(&area_name) {
                if area.frame_type == FRAME_AREA {
                    area.area_sounds.push(frm_name);
                }
            }
        }

        OPENBIN_OK
    }

    fn parse_objects_chunk(
        &mut self,
        reader: &mut ChunkReader<'_>,
        version: i16,
        version_minor: i16,
        pending_sectors: &mut Vec<(String, i32, String)>,
        pending_areas: &mut Vec<(String, String)>,
        chunk_budget: &mut usize,
    ) -> bool {
        while reader.remaining() > 0 {
            if !consume_budget(chunk_budget) {
                return false;
            }
            let Some(otype) = reader.rascend() else {
                return false;
            };
            if otype == CT_OBJECT {
                let mut frame_type = FRAME_NULL;
                let mut visual_type = 0u32;
                let mut frm_name: Option<String> = None;
                let mut obj_flags = 0u32;
                let mut pos = Vec3::zero();
                let mut world_pos = Vec3::zero();
                let mut world_pos_read = false;
                let mut rot = Quat::identity();
                let mut scale = Vec3::new(1.0, 1.0, 1.0);
                let mut parent_name: Option<String> = None;

                while reader.remaining() > 0 {
                    if !consume_budget(chunk_budget) {
                        return false;
                    }
                    let Some(sub) = reader.rascend() else {
                        return false;
                    };
                    match sub {
                        CT_FRAME_TYPE => {
                            let Some(v) = reader.read_i32() else {
                                return false;
                            };
                            frame_type = v;
                            reader.descend();
                        }
                        CT_VISUAL_TYPE => {
                            let Some(v) = reader.read_u32() else {
                                return false;
                            };
                            visual_type = v;
                            reader.descend();
                        }
                        CT_NAME => {
                            let Some(s) = reader.read_chunk_string() else {
                                return false;
                            };
                            if frame_type == FRAME_NULL {
                                if self.scene.frames.contains_key(&s) {
                                    frm_name = Some(s);
                                } else {
                                    frm_name = None;
                                }
                            } else if !self.scene.frames.contains_key(&s) {
                                let created = SceneFrame::new(s.clone(), frame_type, visual_type);
                                self.scene.frames.insert(s.clone(), created);
                                obj_flags |= OBJF_CREATED;
                                frm_name = Some(s);
                            }
                        }
                        CT_POS => {
                            let Some(v) = reader.read_vec3() else {
                                return false;
                            };
                            reader.descend();
                            pos = v;
                            obj_flags |= OBJF_POS;
                        }
                        CT_WORLD_POS => {
                            let Some(v) = reader.read_vec3() else {
                                return false;
                            };
                            reader.descend();
                            world_pos = v;
                            world_pos_read = true;
                        }
                        CT_ROT => {
                            let Some(q) = reader.read_quat() else {
                                return false;
                            };
                            reader.descend();
                            rot = q;
                            obj_flags |= OBJF_ROT;
                        }
                        CT_SCALE => {
                            let Some(v) = reader.read_vec3() else {
                                return false;
                            };
                            reader.descend();
                            scale = v;
                            obj_flags |= OBJF_SCALE;
                        }
                        CT_LIGHT => {
                            if let Some(ref name) = frm_name {
                                if self
                                    .scene
                                    .frames
                                    .get(name)
                                    .is_some_and(|f| f.frame_type == FRAME_LIGHT)
                                {
                                    if !self.parse_light_chunk(
                                        reader,
                                        name,
                                        version,
                                        version_minor,
                                        pending_sectors,
                                        chunk_budget,
                                    ) {
                                        return false;
                                    }
                                    obj_flags |= OBJF_LIGHT;
                                }
                            }
                            reader.descend();
                        }
                        CT_SOUND => {
                            if let Some(ref name) = frm_name {
                                if self
                                    .scene
                                    .frames
                                    .get(name)
                                    .is_some_and(|f| f.frame_type == FRAME_SOUND)
                                {
                                    if !self.parse_sound_chunk(
                                        reader,
                                        name,
                                        pending_sectors,
                                        pending_areas,
                                        chunk_budget,
                                    ) {
                                        return false;
                                    }
                                    obj_flags |= OBJF_SOUND;
                                }
                            }
                            reader.descend();
                        }
                        CT_SECTOR_SOUND_DATA => {
                            if let Some(ref name) = frm_name {
                                if self
                                    .scene
                                    .frames
                                    .get(name)
                                    .is_some_and(|f| f.frame_type == FRAME_SECTOR)
                                {
                                    while reader.remaining() > 0 {
                                        if !consume_budget(chunk_budget) {
                                            return false;
                                        }
                                        let Some(idx) = reader.rascend() else {
                                            return false;
                                        };
                                        let Some(val) = reader.read_u32() else {
                                            return false;
                                        };
                                        if let Some(frm) = self.scene.frames.get_mut(name) {
                                            if idx == SSD_ROOM_LF {
                                                frm.sector_sound_data.insert(
                                                    SSD_ROOM,
                                                    SectorSoundDatum::Scalar(val),
                                                );
                                            }
                                            frm.sector_sound_data
                                                .insert(idx, SectorSoundDatum::Scalar(val));
                                        }
                                        reader.descend();
                                    }
                                    obj_flags |= OBJF_SECTOR;
                                }
                            }
                            reader.descend();
                        }
                        CT_SECTOR_SOUND_DATA2 => {
                            if let Some(ref name) = frm_name {
                                if self
                                    .scene
                                    .frames
                                    .get(name)
                                    .is_some_and(|f| f.frame_type == FRAME_SECTOR)
                                {
                                    while reader.remaining() > 0 {
                                        if !consume_budget(chunk_budget) {
                                            return false;
                                        }
                                        let Some(idx) = reader.rascend() else {
                                            return false;
                                        };
                                        match idx {
                                            SSD_REFLECTIONS_PAN | SSD_REVERB_PAN => {
                                                let Some(v) = reader.read_vec3() else {
                                                    return false;
                                                };
                                                if let Some(frm) = self.scene.frames.get_mut(name) {
                                                    frm.sector_sound_data
                                                        .insert(idx, SectorSoundDatum::Pan(v));
                                                }
                                            }
                                            _ => {
                                                let Some(val) = reader.read_u32() else {
                                                    return false;
                                                };
                                                if let Some(frm) = self.scene.frames.get_mut(name) {
                                                    frm.sector_sound_data
                                                        .insert(idx, SectorSoundDatum::Scalar(val));
                                                }
                                            }
                                        }
                                        reader.descend();
                                    }
                                    obj_flags |= OBJF_SECTOR;
                                }
                            }
                            reader.descend();
                        }
                        CT_UNKNOWN_B100 => {
                            reader.descend();
                        }
                        CT_LENSFLARE => {
                            if version >= 5 {
                                if let Some(ref name) = frm_name {
                                    if self.scene.frames.contains_key(name) {
                                        let mut lf = LensFlareProps::default();
                                        while reader.remaining() > 0 {
                                            if !consume_budget(chunk_budget) {
                                                return false;
                                            }
                                            let Some(lt) = reader.rascend() else {
                                                return false;
                                            };
                                            match lt {
                                                CT_LENSFLARE_SIZE => {
                                                    let Some(v) = reader.read_f32_finite() else {
                                                        return false;
                                                    };
                                                    lf.size = v;
                                                }
                                                CT_LENSFLARE_INTENSITY => {
                                                    let Some(v) = reader.read_f32_finite() else {
                                                        return false;
                                                    };
                                                    lf.intensity = v;
                                                }
                                                CT_LENSFLARE_TEST_INTERVAL => {
                                                    let Some(v) = reader.read_f32_finite() else {
                                                        return false;
                                                    };
                                                    lf.test_interval =
                                                        if v >= 0.0 { v as u32 } else { 0 };
                                                }
                                                CT_LENSFLARE_FADE_IN => {
                                                    let Some(v) = reader.read_f32_finite() else {
                                                        return false;
                                                    };
                                                    lf.fade_in = v;
                                                }
                                                CT_LENSFLARE_FADE_OUT => {
                                                    let Some(v) = reader.read_f32_finite() else {
                                                        return false;
                                                    };
                                                    lf.fade_out = v;
                                                }
                                                CT_LENSFLARE_RANGE => {
                                                    let Some(v) = reader.read_f32_finite() else {
                                                        return false;
                                                    };
                                                    lf.range = v;
                                                }
                                                _ => {}
                                            }
                                            reader.descend();
                                        }
                                        if let Some(frm) = self.scene.frames.get_mut(name) {
                                            frm.lensflare = Some(lf);
                                        }
                                        obj_flags |= OBJF_VISUAL;
                                    }
                                }
                            }
                            reader.descend();
                        }
                        CT_PARENT => {
                            if frm_name.is_some() {
                                let Some(pt) = reader.rascend() else {
                                    return false;
                                };
                                if pt == CT_NAME {
                                    let Some(pname) = reader.read_chunk_string() else {
                                        return false;
                                    };
                                    if self.scene.frames.contains_key(&pname) {
                                        parent_name = Some(pname);
                                        obj_flags |= OBJF_PARENT;
                                    } else if world_pos_read {
                                        pos = world_pos;
                                    }
                                } else {
                                    reader.descend();
                                }
                            }
                            reader.descend();
                        }
                        CT_MODEL => {
                            let is_model = frm_name.as_ref().is_some_and(|n| {
                                self.scene
                                    .frames
                                    .get(n)
                                    .is_some_and(|f| f.frame_type == FRAME_MODEL)
                            });
                            if is_model {
                                let Some(mut model_name) = reader.read_chunk_string() else {
                                    return false;
                                };
                                if model_name.is_empty() {
                                    if let Some(n) = frm_name.take() {
                                        self.scene.frames.remove(&n);
                                    }
                                } else {
                                    if let Some(dot_idx) = model_name.rfind('.') {
                                        model_name.truncate(dot_idx);
                                    }
                                    model_name.push_str(".i3d");
                                    if let Some(ref n) = frm_name {
                                        if let Some(frm) = self.scene.frames.get_mut(n) {
                                            frm.model_file = Some(model_name);
                                        }
                                    }
                                }
                            } else {
                                reader.descend();
                            }
                        }
                        CT_DUMMY_BBOX => {
                            let Some(min) = reader.read_vec3() else {
                                return false;
                            };
                            let Some(max) = reader.read_vec3() else {
                                return false;
                            };
                            reader.descend();
                            if let Some(ref name) = frm_name {
                                if let Some(frm) = self.scene.frames.get_mut(name) {
                                    if frm.frame_type == FRAME_DUMMY {
                                        frm.dummy_bbox = Some(BBox { min, max });
                                    }
                                }
                            }
                        }
                        CT_CHANGE_VISUAL_TYPE => {
                            let Some(new_vt) = reader.read_u32() else {
                                return false;
                            };
                            reader.descend();
                            if let Some(ref name) = frm_name {
                                if let Some(frm) = self.scene.frames.get_mut(name) {
                                    if frm.frame_type == FRAME_VISUAL && frm.visual_type != new_vt {
                                        frm.visual_type = new_vt;
                                        frm.has_mesh = new_vt == I3D_VISUAL_OBJECT
                                            || new_vt == I3D_VISUAL_LIT_OBJECT;
                                        obj_flags |= OBJF_VISUAL;
                                    }
                                }
                            }
                        }
                        CT_LIGHTMAP => {
                            if version >= 3 {
                                if let Some(ref name) = frm_name {
                                    if self.scene.frames.get(name).is_some_and(|f| {
                                        f.frame_type == FRAME_VISUAL
                                            && f.visual_type == I3D_VISUAL_LIT_OBJECT
                                    }) {
                                        let rem = reader.remaining();
                                        let Some(raw) = reader.read_bytes(rem) else {
                                            return false;
                                        };
                                        if let Some(frm) = self.scene.frames.get_mut(name) {
                                            frm.lightmap_bytes = raw.to_vec();
                                        }
                                        obj_flags |= OBJF_VISUAL;
                                    }
                                }
                            }
                            reader.descend();
                        }
                        CT_OCCLUDER => {
                            if let Some(ref name) = frm_name {
                                if self
                                    .scene
                                    .frames
                                    .get(name)
                                    .is_some_and(|f| f.frame_type == FRAME_OCCLUDER)
                                {
                                    let Some((verts, faces)) = reader.read_mesh_geometry() else {
                                        return false;
                                    };
                                    if let Some(frm) = self.scene.frames.get_mut(name) {
                                        frm.occluder_verts = verts;
                                        frm.occluder_faces = faces;
                                    }
                                    obj_flags |= OBJF_OCCLUDER;
                                }
                            }
                            reader.descend();
                        }
                        CT_AREA => {
                            if let Some(ref name) = frm_name {
                                if self
                                    .scene
                                    .frames
                                    .get(name)
                                    .is_some_and(|f| f.frame_type == FRAME_AREA)
                                {
                                    let Some((verts, faces)) = reader.read_mesh_geometry() else {
                                        return false;
                                    };
                                    if let Some(frm) = self.scene.frames.get_mut(name) {
                                        frm.area_verts = verts;
                                        frm.area_faces = faces;
                                    }
                                    obj_flags |= OBJF_AREA;
                                }
                            }
                            reader.descend();
                        }
                        CT_HIDDEN => {
                            let is_sound = frm_name.as_ref().is_some_and(|n| {
                                self.scene
                                    .frames
                                    .get(n)
                                    .is_some_and(|f| f.frame_type == FRAME_SOUND)
                            });
                            if !is_sound {
                                obj_flags |= OBJF_HIDDEN;
                            }
                            reader.descend();
                        }
                        _ => {
                            reader.descend();
                        }
                    }
                }

                if let Some(ref name) = frm_name {
                    if let Some(frm) = self.scene.frames.get_mut(name) {
                        if (obj_flags & OBJF_PARENT) != 0 && parent_name.is_some() {
                            frm.parent = parent_name;
                        }
                        if (obj_flags & OBJF_POS) != 0 {
                            frm.pos = pos;
                        }
                        if (obj_flags & OBJF_ROT) != 0 {
                            frm.rot = rot;
                        }
                        if (obj_flags & OBJF_SCALE) != 0 {
                            frm.scale = scale;
                        }
                        if (obj_flags & OBJF_HIDDEN) != 0 {
                            frm.on = false;
                        }
                        if frm.frame_type == FRAME_MODEL && frm.has_anim_set {
                            self.anim_models.push(name.clone());
                        }
                        if (obj_flags & OBJF_CREATED) != 0 && (obj_flags & OBJF_PARENT) == 0 {
                            frm.sector_assigned = true;
                        }
                    }
                }
            }
            reader.descend();
        }
        true
    }

    fn parse_light_chunk(
        &mut self,
        reader: &mut ChunkReader<'_>,
        frm_name: &str,
        version: i16,
        version_minor: i16,
        pending_sectors: &mut Vec<(String, i32, String)>,
        chunk_budget: &mut usize,
    ) -> bool {
        let mut props = LightProps::default();
        while reader.remaining() > 0 {
            if !consume_budget(chunk_budget) {
                return false;
            }
            let Some(lt) = reader.rascend() else {
                return false;
            };
            match lt {
                CT_LIGHT_TYPE => {
                    let Some(v) = reader.read_u32() else {
                        return false;
                    };
                    props.light_type = v;
                    reader.descend();
                }
                CT_LIGHT_COLOR => {
                    let Some(v) = reader.read_vec3() else {
                        return false;
                    };
                    props.diffuse = v;
                    reader.descend();
                }
                CT_LIGHT_POWER => {
                    let Some(v) = reader.read_f32_finite() else {
                        return false;
                    };
                    props.diffuse_power = v;
                    reader.descend();
                }
                CT_LIGHT_CONE => {
                    let Some(c0) = reader.read_f32_finite() else {
                        return false;
                    };
                    let Some(c1) = reader.read_f32_finite() else {
                        return false;
                    };
                    props.cone_inner = c0;
                    props.cone_outer = c1;
                    reader.descend();
                }
                CT_LIGHT_RANGE => {
                    let Some(mut r0) = reader.read_f32_finite() else {
                        return false;
                    };
                    let Some(mut r1) = reader.read_f32_finite() else {
                        return false;
                    };
                    if r0 <= MRG_ZERO {
                        r0 = 0.1;
                    }
                    if r1 <= r0 {
                        r1 = r0 + 0.1;
                    }
                    props.range_near = r0;
                    props.range_far = r1;
                    reader.descend();
                }
                CT_LIGHT_MODE => {
                    let Some(mut mode) = reader.read_u32() else {
                        return false;
                    };
                    let ver_num = i32::from(version)
                        .saturating_mul(100)
                        .saturating_add(i32::from(version_minor));
                    if ver_num < 510 {
                        mode |= I3DLIGHTMODE_LIGHTNESS;
                    }
                    props.mode = mode;
                    reader.descend();
                }
                CT_LIGHT_SECTOR => {
                    let Some(sct_name) = reader.read_chunk_string() else {
                        return false;
                    };
                    if let Some(sct) = self.scene.frames.get_mut(&sct_name) {
                        if sct.frame_type == FRAME_SECTOR {
                            sct.sector_lights.push(frm_name.to_string());
                            props.sectors.push(sct_name);
                            continue;
                        }
                    }
                    pending_sectors.push((frm_name.to_string(), FRAME_LIGHT, sct_name));
                }
                _ => {
                    reader.descend();
                }
            }
        }
        if let Some(frm) = self.scene.frames.get_mut(frm_name) {
            frm.light = Some(props);
        }
        true
    }

    fn parse_sound_chunk(
        &mut self,
        reader: &mut ChunkReader<'_>,
        frm_name: &str,
        pending_sectors: &mut Vec<(String, i32, String)>,
        pending_areas: &mut Vec<(String, String)>,
        chunk_budget: &mut usize,
    ) -> bool {
        let mut props = SoundProps::default();
        if let Some(frm) = self.scene.frames.get_mut(frm_name) {
            frm.on = false;
        }
        while reader.remaining() > 0 {
            if !consume_budget(chunk_budget) {
                return false;
            }
            let Some(st) = reader.rascend() else {
                return false;
            };
            match st {
                CT_NAME => {
                    let Some(s) = reader.read_chunk_string() else {
                        return false;
                    };
                    props.file_name = s;
                }
                CT_SOUND_TYPE => {
                    let Some(v) = reader.read_u32() else {
                        return false;
                    };
                    props.sound_type = v;
                    reader.descend();
                }
                CT_SOUND_VOLUME => {
                    let Some(v) = reader.read_f32_finite() else {
                        return false;
                    };
                    props.volume = v;
                    reader.descend();
                }
                CT_SOUND_OUTVOL => {
                    let Some(v) = reader.read_f32_finite() else {
                        return false;
                    };
                    props.out_vol = v;
                    reader.descend();
                }
                CT_SOUND_CONE => {
                    let Some(c0) = reader.read_f32_finite() else {
                        return false;
                    };
                    let Some(c1) = reader.read_f32_finite() else {
                        return false;
                    };
                    props.cone_inner = c0;
                    props.cone_outer = c1;
                    reader.descend();
                }
                CT_SOUND_RANGE => {
                    let Some(r0) = reader.read_f32_finite() else {
                        return false;
                    };
                    let Some(r1) = reader.read_f32_finite() else {
                        return false;
                    };
                    let Some(r2) = reader.read_f32_finite() else {
                        return false;
                    };
                    props.range_near = r0;
                    props.range_far = r1;
                    props.range_mid = r2;
                    props.range_mid_vol = 1.0;
                    reader.descend();
                }
                CT_SOUND_RANGE_VOL => {
                    let Some(r0) = reader.read_f32_finite() else {
                        return false;
                    };
                    let Some(r1) = reader.read_f32_finite() else {
                        return false;
                    };
                    let Some(r2) = reader.read_f32_finite() else {
                        return false;
                    };
                    let Some(r3) = reader.read_f32_finite() else {
                        return false;
                    };
                    props.range_near = r0;
                    props.range_far = r1;
                    props.range_mid = r2;
                    props.range_mid_vol = r3;
                    reader.descend();
                }
                CT_SOUND_LOOP => {
                    props.looped = true;
                    reader.descend();
                }
                CT_SOUND_UNKNOWN_4067 => {
                    reader.descend();
                }
                CT_SOUND_FREQUENCY => {
                    let Some(v) = reader.read_f32_finite() else {
                        return false;
                    };
                    props.frequency = v;
                    reader.descend();
                }
                CT_SOUND_SECTOR => {
                    let Some(sct_name) = reader.read_chunk_string() else {
                        return false;
                    };
                    if let Some(sct) = self.scene.frames.get_mut(&sct_name) {
                        if sct.frame_type == FRAME_SECTOR {
                            sct.sector_sounds.push(frm_name.to_string());
                            props.sectors.push(sct_name);
                            continue;
                        }
                    }
                    pending_sectors.push((frm_name.to_string(), FRAME_SOUND, sct_name));
                }
                CT_SOUND_AREA => {
                    let Some(area_name) = reader.read_chunk_string() else {
                        return false;
                    };
                    if let Some(area) = self.scene.frames.get_mut(&area_name) {
                        if area.frame_type == FRAME_AREA {
                            area.area_sounds.push(frm_name.to_string());
                            props.areas.push(area_name);
                            continue;
                        }
                    }
                    pending_areas.push((frm_name.to_string(), area_name));
                }
                _ => {
                    reader.descend();
                }
            }
        }
        if let Some(frm) = self.scene.frames.get_mut(frm_name) {
            frm.sound = Some(props);
            frm.on = true;
        }
        true
    }

    fn parse_tshifts_chunk(
        &mut self,
        reader: &mut ChunkReader<'_>,
        chunk_budget: &mut usize,
    ) -> bool {
        while reader.remaining() > 0 {
            if !consume_budget(chunk_budget) {
                return false;
            }
            let Some(tt) = reader.rascend() else {
                return false;
            };
            if tt == CT_TSHIFT {
                let Some(shift_flags) = reader.read_u16() else {
                    return false;
                };
                let Some(u_speed) = reader.read_f32_finite() else {
                    return false;
                };
                let Some(v_speed) = reader.read_f32_finite() else {
                    return false;
                };
                let Some(len) = reader.read_i32() else {
                    return false;
                };
                if len < 0 || (len as usize) > 255 {
                    return false;
                }
                let Some(raw) = reader.read_bytes(len as usize) else {
                    return false;
                };
                let end = c_strlen(raw);
                let fname = String::from_utf8_lossy(&raw[..end]).into_owned();
                if let Some(frm) = self.scene.frames.get(&fname) {
                    if frm.frame_type == FRAME_VISUAL
                        && (frm.visual_type == I3D_VISUAL_LIT_OBJECT
                            || frm.visual_type == I3D_VISUAL_OBJECT)
                        && frm.has_mesh
                    {
                        self.tshift
                            .add(TShiftElem::init(fname, u_speed, v_speed, shift_flags));
                    }
                }
            }
            reader.descend();
        }
        true
    }

    fn parse_actors_chunk(
        &mut self,
        reader: &mut ChunkReader<'_>,
        chunk_budget: &mut usize,
    ) -> bool {
        while reader.remaining() > 0 {
            if !consume_budget(chunk_budget) {
                return false;
            }
            let Some(at) = reader.rascend() else {
                return false;
            };
            if at == CT_ACTOR {
                let mut target_frame: Option<String> = None;
                let mut actor_idx: Option<usize> = None;
                while reader.remaining() > 0 {
                    if !consume_budget(chunk_budget) {
                        return false;
                    }
                    let Some(sub) = reader.rascend() else {
                        return false;
                    };
                    match sub {
                        CT_ACTOR_FRAME => {
                            let Some(fname) = reader.read_chunk_string() else {
                                return false;
                            };
                            actor_idx = None;
                            target_frame = match self.scene.frames.get(&fname) {
                                Some(f) if f.actor_index.is_none() => Some(fname),
                                _ => None,
                            };
                        }
                        CT_ACTOR_TYPE => {
                            let Some(atype) = reader.read_i32() else {
                                return false;
                            };
                            reader.descend();
                            if let Some(ref fname) = target_frame {
                                let idx = self.actors.len();
                                self.actors.push(MissionActorRecord {
                                    frame_name: fname.clone(),
                                    actor_type: atype,
                                    payload: Vec::new(),
                                });
                                if let Some(frm) = self.scene.frames.get_mut(fname) {
                                    frm.actor_index = Some(idx);
                                }
                                actor_idx = Some(idx);
                            }
                        }
                        CT_ACTOR_DATA => {
                            if let Some(idx) = actor_idx {
                                let rem = reader.remaining();
                                if rem > 0 {
                                    let Some(raw) = reader.read_bytes(rem) else {
                                        return false;
                                    };
                                    self.actors[idx].payload = raw.to_vec();
                                }
                            }
                            reader.descend();
                        }
                        _ => {
                            reader.descend();
                        }
                    }
                }
            }
            reader.descend();
        }
        true
    }
}

fn consume_budget(budget: &mut usize) -> bool {
    if *budget == 0 {
        return false;
    }
    *budget -= 1;
    true
}

/// Safe binary reader mirroring `C_chunk` (`game/C_chunk.h`).
struct ChunkReader<'a> {
    data: &'a [u8],
    pos: usize,
    stack: Vec<usize>,
}

impl<'a> ChunkReader<'a> {
    fn new(data: &'a [u8]) -> Self {
        Self {
            data,
            pos: 0,
            stack: Vec::new(),
        }
    }

    fn current_end(&self) -> usize {
        self.stack.last().copied().unwrap_or(self.data.len())
    }

    fn remaining(&self) -> usize {
        self.current_end().saturating_sub(self.pos)
    }

    fn rascend(&mut self) -> Option<u16> {
        if self.stack.len() >= MAX_DEPTH || self.remaining() < 6 {
            return None;
        }
        let ctype = u16::from_le_bytes([self.data[self.pos], self.data[self.pos + 1]]);
        let size = i32::from_le_bytes([
            self.data[self.pos + 2],
            self.data[self.pos + 3],
            self.data[self.pos + 4],
            self.data[self.pos + 5],
        ]);
        if size < 6 {
            return None;
        }
        let end = self.pos.checked_add(size as usize)?;
        if end > self.current_end() {
            return None;
        }
        self.pos += 6;
        self.stack.push(end);
        Some(ctype)
    }

    fn descend(&mut self) {
        if let Some(end) = self.stack.pop() {
            self.pos = end.min(self.data.len());
        }
    }

    fn read_bytes(&mut self, len: usize) -> Option<&'a [u8]> {
        if len > self.remaining() {
            return None;
        }
        let start = self.pos;
        let end = start.checked_add(len)?;
        self.pos = end;
        self.data.get(start..end)
    }

    fn read_u16(&mut self) -> Option<u16> {
        let b = self.read_bytes(2)?;
        Some(u16::from_le_bytes([b[0], b[1]]))
    }

    fn read_i16(&mut self) -> Option<i16> {
        let b = self.read_bytes(2)?;
        Some(i16::from_le_bytes([b[0], b[1]]))
    }

    fn read_u32(&mut self) -> Option<u32> {
        let b = self.read_bytes(4)?;
        Some(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }

    fn read_i32(&mut self) -> Option<i32> {
        let b = self.read_bytes(4)?;
        Some(i32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }

    fn read_f32_finite(&mut self) -> Option<f32> {
        let bits = self.read_u32()?;
        let v = f32::from_bits(bits);
        if v.is_finite() {
            Some(v)
        } else {
            None
        }
    }

    fn read_vec3(&mut self) -> Option<Vec3> {
        let x = self.read_f32_finite()?;
        let y = self.read_f32_finite()?;
        let z = self.read_f32_finite()?;
        Some(Vec3::new(x, y, z))
    }

    fn read_quat(&mut self) -> Option<Quat> {
        let s = self.read_f32_finite()?;
        let v = self.read_vec3()?;
        Some(Quat { s, v })
    }

    /// Mirrors `C_chunk::ReadString` (at most 999 bytes, NUL-terminated, then descends).
    fn read_chunk_string(&mut self) -> Option<String> {
        let take = self.remaining().min(FSTRING_MAX_LEN);
        let raw = self.read_bytes(take)?;
        let end = c_strlen(raw);
        let s = String::from_utf8_lossy(&raw[..end]).into_owned();
        self.descend();
        Some(s)
    }

    fn read_mesh_geometry(&mut self) -> Option<(Vec<Vec3>, Vec<u16>)> {
        let num_verts = self.read_u32()? as usize;
        if num_verts > MAX_MESH_ELEMENTS {
            return None;
        }
        let vert_bytes = num_verts.checked_mul(12)?;
        if vert_bytes > self.remaining() {
            return None;
        }
        let mut verts = Vec::new();
        verts.try_reserve_exact(num_verts).ok()?;
        for _ in 0..num_verts {
            verts.push(self.read_vec3()?);
        }
        let num_faces = self.read_u32()? as usize;
        if num_faces > MAX_MESH_ELEMENTS {
            return None;
        }
        let num_indices = num_faces.checked_mul(3)?;
        let face_bytes = num_indices.checked_mul(2)?;
        if face_bytes > self.remaining() {
            return None;
        }
        let mut faces = Vec::new();
        faces.try_reserve_exact(num_indices).ok()?;
        for _ in 0..num_indices {
            faces.push(self.read_u16()?);
        }
        Some((verts, faces))
    }
}

// ---------------------------------------------------------------------------
// Unit Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    fn push_chunk(dst: &mut Vec<u8>, ctype: u16, payload: &[u8]) {
        dst.extend_from_slice(&ctype.to_le_bytes());
        let total = (6 + payload.len()) as i32;
        dst.extend_from_slice(&total.to_le_bytes());
        dst.extend_from_slice(payload);
    }

    fn push_vec3(dst: &mut Vec<u8>, v: Vec3) {
        dst.extend_from_slice(&v.x.to_le_bytes());
        dst.extend_from_slice(&v.y.to_le_bytes());
        dst.extend_from_slice(&v.z.to_le_bytes());
    }

    #[test]
    fn cstr_rep_alloc_new_and_release() {
        let rep_alloc = CStrRep::alloc_for_len(CSTR_REP_HEADER_SIZE, 5).expect("alloc");
        assert_eq!(rep_alloc.alloc_bytes, 14);
        assert_eq!(rep_alloc.data.len(), 6);
        assert!(CStrRep::alloc_for_len(CSTR_REP_HEADER_SIZE, MAX_CSTR_LEN + 1).is_none());

        let mut rep = CStrRep::new(b"mafia!", 5).expect("new");
        assert_eq!(rep.ref_count, 1);
        assert_eq!(rep.size, 5);
        assert_eq!(rep.payload(), b"mafia");
        assert_eq!(rep.data[5], 0);
        rep.ref_count = 2;
        assert!(!rep.release());
        assert_eq!(rep.ref_count, 1);
        assert!(rep.release());
        assert_eq!(rep.ref_count, 0);
        assert!(CStrRep::new(b"abc", -1).is_none());
    }

    #[test]
    fn cstr_assign_concat_as_cstr_destroy_and_match() {
        let mut s = CStr::empty();
        assert_eq!(s.as_cstr(), "");
        s.assign_cstr(Some(b"Lost\0Ignored"));
        assert_eq!(s.as_cstr(), "Lost");
        assert_eq!(s.size(), 4);
        assert_eq!(s.ref_count(), 1);

        let joined = s.concat_cstr(b" Heaven");
        assert_eq!(joined.as_cstr(), "Lost Heaven");

        let from_empty = CStr::empty().concat_cstr(b"Salieri");
        assert_eq!(from_empty.as_cstr(), "Salieri");

        // Wildcard matching (case-insensitive, ? single char, * rest).
        assert!(joined.match_mask(&CStr::from_text("lost heaven")));
        assert!(joined.match_mask(&CStr::from_text("L?ST*")));
        assert!(joined.match_mask(&CStr::from_text("LOST?HEAVEN")));
        assert!(!joined.match_mask(&CStr::from_text("LOST?HEAV")));
        assert!(!joined.match_mask(&CStr::from_text("")));
        assert!(CStr::empty().match_mask(&CStr::empty()));
        assert!(!CStr::empty().match_mask(&CStr::from_text("*")));

        let clone = s.clone();
        assert_eq!(s.ref_count(), 2);
        s.destroy();
        assert_eq!(s.as_cstr(), "");
        assert_eq!(clone.ref_count(), 1);

        s.assign_cstr(None);
        assert_eq!(s.as_cstr(), "");
    }

    #[test]
    fn vector_math_helpers() {
        let mut n = Vec3::zero();
        n.get_normal(
            Vec3::new(0.0, 0.0, 1.0),
            Vec3::new(0.0, 0.0, 0.0),
            Vec3::new(1.0, 0.0, 0.0),
        );
        // (w1 - v1) x (u1 - v1) = (1,0,0) x (0,0,1) = (0,-1,0)
        assert!((n.x - 0.0).abs() < 1e-6);
        assert!((n.y - (-1.0)).abs() < 1e-6);
        assert!((n.z - 0.0).abs() < 1e-6);

        // Non-finite guard
        n.get_normal(Vec3::new(f32::NAN, 0.0, 0.0), Vec3::zero(), Vec3::zero());
        assert_eq!(n, Vec3::zero());

        let dist_plane = Vec3::new(0.0, 5.0, 0.0)
            .distance_to_plane(Vec3::new(0.0, 2.0, 0.0), Vec3::new(0.0, 1.0, 0.0));
        assert!((dist_plane - 3.0).abs() < 1e-6);

        let v2 = Vec2::new(3.0, 4.0);
        assert!((v2.magnitude() - 5.0).abs() < 1e-6);
        assert_eq!(Vec2::new(f32::INFINITY, 1.0).magnitude(), 0.0);

        // Line through (0,0) along (1,0): left normal is (0,1), distance to (5, 3) is 3.0
        let d2 = Vec2::new(5.0, 3.0).distance_to_line(Vec2::new(0.0, 0.0), Vec2::new(2.0, 0.0));
        assert!((d2 - 3.0).abs() < 1e-6);
    }

    #[test]
    fn effects_hierarchy_destructors() {
        let mut sub = EffectSubpart::new();
        sub.base.name.assign_cstr(Some(b"smoke_sub"));
        sub.destroy();
        assert!(sub.destroyed);
        assert_eq!(sub.base.name.as_cstr(), "");

        let mut part = EffectPart::new();
        part.base.name.assign_cstr(Some(b"smoke_part"));
        part.frame.assign_cstr(Some(b"emit0"));
        part.subparts.push(EffectSubpart::new());
        assert!(part.scalar_deleting_destroy(1));
        assert!(part.destroyed);
        assert!(part.subparts.is_empty());
        assert_eq!(part.frame.as_cstr(), "");

        let mut eff = Effect::new();
        eff.base.name.assign_cstr(Some(b"dymovnice"));
        eff.model.assign_cstr(Some(b"smoke.i3d"));
        eff.parts.push(EffectPart::new());
        eff.destroy();
        assert!(eff.destroyed);
        assert!(eff.parts.is_empty());
        assert_eq!(eff.model.as_cstr(), "");
    }

    #[test]
    fn switch_light_map_skips_sectors() {
        let mut root = LightMapFrame::new(FRAME_VISUAL, I3D_VISUAL_LIT_OBJECT);
        root.constructed_levels = vec![true, true];

        let mut child_lit = LightMapFrame::new(FRAME_VISUAL, I3D_VISUAL_LIT_OBJECT);
        child_lit.constructed_levels = vec![true, true];

        let mut child_unbuilt = LightMapFrame::new(FRAME_VISUAL, I3D_VISUAL_LIT_OBJECT);
        child_unbuilt.constructed_levels = vec![true, false];

        let mut sector = LightMapFrame::new(FRAME_SECTOR, 0);
        let mut inside_sector = LightMapFrame::new(FRAME_VISUAL, I3D_VISUAL_LIT_OBJECT);
        inside_sector.constructed_levels = vec![true, true];
        sector.children.push(inside_sector);

        root.children.push(child_lit);
        root.children.push(child_unbuilt);
        root.children.push(sector);

        let changed = switch_light_map(&mut root, 1);
        assert_eq!(changed, 2);
        assert_eq!(root.active_level, 1);
        assert_eq!(root.children[0].active_level, 1);
        assert_eq!(root.children[1].active_level, 0);
        assert_eq!(root.children[2].children[0].active_level, 0);
    }

    #[test]
    fn cutscene_anim_names_and_dta_load() {
        let mut names = CutsceneAnimNames::new();
        assert_eq!(names.new_id(), 0x101);
        assert_eq!(names.new_id(), 0x102);
        assert!(names.add_item(0x101, "walk.5ds"));
        assert!(names.add_item(0x101, "walk_dup.5ds"));
        assert!(names.add_item(0x102, "run.5ds"));
        assert_eq!(names.get_num_items(), 3);
        assert_eq!(names.find_id("run.5ds"), 0x102);
        assert_eq!(names.find_id("missing"), -1);
        assert_eq!(names.get_name(0x101).as_deref(), Some("walk.5ds"));
        assert_eq!(names.get_name(999), None);

        names.set_value(0x101, 42);
        assert_eq!(names.get_value(0x101), 42);
        assert_eq!(names.get_value(999), 0);

        names.reset();
        assert_eq!(names.get_num_items(), 0);
        assert_eq!(names.last_id(), 0x102);

        // Serialize 2 entries for load_dta.
        let mut raw = Vec::new();
        raw.extend_from_slice(&2i32.to_le_bytes());
        raw.extend_from_slice(&0x105i32.to_le_bytes());
        for (id, s) in [(7i32, b"idle.5ds" as &[u8]), (8i32, b"talk.5ds" as &[u8])] {
            raw.extend_from_slice(&id.to_le_bytes());
            let mut buf = [0u8; ANIM_NAME_BUF_LEN];
            buf[..s.len()].copy_from_slice(s);
            raw.extend_from_slice(&buf);
        }
        assert!(names.load_dta(&raw));
        assert_eq!(names.get_num_items(), 2);
        assert_eq!(names.last_id(), 0x105);
        assert_eq!(names.find_id("talk.5ds"), 8);
        assert_eq!(names.get_value(7), 0);

        // Truncated DTA leaves state intact (atomic staging).
        assert!(!names.load_dta(&raw[..raw.len() - 5]));
        assert_eq!(names.get_num_items(), 2);

        // CutsceneTck and CutsceneAnim destructors.
        let mut anim = CutsceneAnim {
            anim_set_id: Some(9),
            tck: CutsceneTck {
                length: 100,
                key_time: 10,
                start_pos: Vec3::zero(),
                end_pos: Vec3::new(1.0, 0.0, 0.0),
                positions: vec![Vec3::zero()],
                directions: vec![Vec3::new(0.0, 0.0, 1.0)],
                has_directions: true,
            },
        };
        anim.destroy();
        assert!(anim.anim_set_id.is_none());
        assert_eq!(anim.tck.length, 0);
        assert!(anim.tck.positions.is_empty());
        assert!(anim.tck.directions.is_empty());
    }

    #[test]
    fn seagull_and_blood_drop() {
        let mut flock = SeagullFlock::new();
        assert_eq!(flock.actor_type, ACTOR_SEAGULL);
        flock.gulls.push(SeagullUnit {
            world_pos: Vec3::new(0.0, 0.8, 10.0),
            state: SEAGULL_FLYING,
            ..SeagullUnit::default()
        });
        flock.gulls.push(SeagullUnit {
            world_pos: Vec3::new(0.0, 0.2, 5.0),
            state: SEAGULL_FLYING,
            ..SeagullUnit::default()
        });
        flock.gulls.push(SeagullUnit {
            world_pos: Vec3::new(0.0, 0.0, 2.0),
            state: SEAGULL_STATE_0,
            ..SeagullUnit::default()
        });

        assert!(!flock.hit(99, Vec3::new(0.0, 0.0, 1.0), Vec3::zero()));
        assert!(flock.hit(HIT_SHOT, Vec3::new(0.0, 0.0, 1.0), Vec3::zero()));
        assert_eq!(flock.gulls[0].state, SEAGULL_FLYING);
        assert_eq!(flock.gulls[1].state, SEAGULL_FALLING);
        assert_eq!(flock.gulls[2].state, SEAGULL_STATE_0);
        assert_eq!(flock.last_hit_sentinel_timer, 2000);

        assert!(flock.scalar_deleting_destroy(1));
        assert!(flock.gulls.is_empty());
        assert!(flock.destroyed);

        let drop = BloodDrop::new();
        assert_eq!(drop.pos, Vec3::zero());
        assert!(!drop.grow);
    }

    #[test]
    fn rmorf_load_raw_set_destroy_and_fstring() {
        let mut raw = Vec::new();
        raw.extend_from_slice(&2i32.to_le_bytes()); // count
        raw.extend_from_slice(&1u32.to_le_bytes()); // mode
        raw.extend_from_slice(&1500u32.to_le_bytes()); // period_base
        raw.extend_from_slice(&250u32.to_le_bytes()); // period_rand
        raw.extend_from_slice(&1u32.to_le_bytes()); // count_base
        raw.extend_from_slice(&2u32.to_le_bytes()); // count_rand
        raw.extend_from_slice(b"headA\0headB\0");

        let mut rmorf = Rmorf::new();
        let consumed = RmorfSetRef::load_raw_set(&mut rmorf.sets, &raw, |name| match name {
            "headA" => Some(RmorfVisualInfo {
                name: name.to_string(),
                num_levels: 4,
                num_regions: 2,
            }),
            "headB" => Some(RmorfVisualInfo {
                name: name.to_string(),
                num_levels: 3,
                num_regions: 5,
            }),
            _ => None,
        })
        .expect("load_raw_set");

        assert_eq!(consumed, raw.len());
        let head = rmorf.sets.as_ref().expect("head");
        assert_eq!(head.count, 2);
        assert_eq!(head.num_levels, 4);
        assert_eq!(head.num_regions, 5);
        assert!((head.weights[0][0] - 1.0).abs() < 1e-6);
        assert_eq!(head.weights[0][1], 0.0);

        rmorf.destroy();
        assert!(rmorf.sets.is_none());

        let formatted = FString::format(
            "missions\\%s\\rmorf_%02d.bin %%",
            &[FormatArg::Str("freeride"), FormatArg::Int(7)],
        );
        assert_eq!(formatted.as_str(), "missions\\freeride\\rmorf_07.bin %");

        let huge = "a".repeat(1200);
        let capped = FString::format("%s", &[FormatArg::Str(&huge)]);
        assert_eq!(capped.as_str().len(), FSTRING_MAX_LEN);
    }

    #[test]
    fn tshift_and_cache_destructors() {
        let mut mgr = TextureShiftManager::new();
        mgr.add(TShiftElem::init(
            "water01".to_string(),
            2.5,
            -2.5,
            TSHIFT_TEXTURE | TSHIFT_ENVIRONMENT,
        ));
        mgr.tick(500); // dt = 0.5s -> u = 1.25 wraps to 0.25, v = -1.25 wraps to -0.25
        let e = &mgr.elems[0];
        assert!((e.u - 0.25).abs() < 1e-6);
        assert!((e.v - (-0.25)).abs() < 1e-6);
        assert!((e.mesh.u_ofs - 0.25).abs() < 1e-6);
        assert!((e.mesh.env_v_ofs - (-0.25)).abs() < 1e-6);

        let mut block = CacheBaseBlock {
            frame_id: Some(3),
            active: true,
            visuals: vec![1, 2],
            models: vec![CacheModelInBlock::default()],
            ..CacheBaseBlock::default()
        };
        block.destroy();
        assert!(block.destroyed);
        assert!(block.visuals.is_empty());
        assert!(block.models.is_empty());
        assert!(!block.active);

        let mut set = CacheModelSet {
            name: Some("lamp.i3d".to_string()),
            instances: vec![CacheModelOne {
                frame_id: Some(1),
                used: true,
            }],
            destroyed: false,
        };
        set.destroy();
        assert!(set.destroyed);
        assert!(set.instances.is_empty());
    }

    #[test]
    fn mission_get_game_get_options_and_open_bin() {
        let mut mission = Mission::new();
        mission.game = Some(MissionGame { id: 77 });
        assert_eq!(mission.get_game().map(|g| g.id), Some(77));
        mission.get_options().particles = 1;
        assert_eq!(mission.options.particles, 1);

        assert_eq!(mission.open_bin(None, 0), OPENBIN_NOFILE);
        assert_eq!(mission.open_bin(Some(&[1, 2]), 0), OPENBIN_CORRUPTED);

        // Build a synthetic scene2.bin with version 4.5, camera range, light,
        // visual object, tshift, and actor.
        let mut scene_body = Vec::new();
        let mut ver = Vec::new();
        ver.extend_from_slice(&4i16.to_le_bytes());
        ver.extend_from_slice(&5i16.to_le_bytes());
        push_chunk(&mut scene_body, CT_VERSION, &ver);

        push_chunk(&mut scene_body, CT_CAMERA_RANGE, &420.0f32.to_le_bytes());

        let mut bg = Vec::new();
        push_vec3(&mut bg, Vec3::new(0.5, 0.5, 0.5));
        push_chunk(&mut scene_body, CT_BG_COLOR, &bg);

        let mut objects_body = Vec::new();
        // Object 1: visual mesh for tshift.
        let mut obj1 = Vec::new();
        push_chunk(&mut obj1, CT_FRAME_TYPE, &FRAME_VISUAL.to_le_bytes());
        push_chunk(&mut obj1, CT_VISUAL_TYPE, &I3D_VISUAL_OBJECT.to_le_bytes());
        push_chunk(&mut obj1, CT_NAME, b"river_mesh\0");
        let mut p1 = Vec::new();
        push_vec3(&mut p1, Vec3::new(1.0, 2.0, 3.0));
        push_chunk(&mut obj1, CT_POS, &p1);
        push_chunk(&mut objects_body, CT_OBJECT, &obj1);

        // Object 2: light referencing a sector created after it (deferred resolution).
        let mut obj2 = Vec::new();
        push_chunk(&mut obj2, CT_FRAME_TYPE, &FRAME_LIGHT.to_le_bytes());
        push_chunk(&mut obj2, CT_NAME, b"lamp01\0");
        let mut light_body = Vec::new();
        push_chunk(&mut light_body, CT_LIGHT_MODE, &0x1u32.to_le_bytes());
        let mut lrange = Vec::new();
        lrange.extend_from_slice(&0.0f32.to_le_bytes());
        lrange.extend_from_slice(&0.0f32.to_le_bytes());
        push_chunk(&mut light_body, CT_LIGHT_RANGE, &lrange);
        push_chunk(&mut light_body, CT_LIGHT_SECTOR, b"late_sector\0");
        push_chunk(&mut obj2, CT_LIGHT, &light_body);
        push_chunk(&mut objects_body, CT_OBJECT, &obj2);

        // Object 3: late_sector itself.
        let mut obj3 = Vec::new();
        push_chunk(&mut obj3, CT_FRAME_TYPE, &FRAME_SECTOR.to_le_bytes());
        push_chunk(&mut obj3, CT_NAME, b"late_sector\0");
        push_chunk(&mut objects_body, CT_OBJECT, &obj3);

        push_chunk(&mut scene_body, CT_OBJECTS, &objects_body);

        // CT_TSHIFTS referencing river_mesh.
        let mut tshifts_body = Vec::new();
        let mut tshift_item = Vec::new();
        tshift_item.extend_from_slice(&TSHIFT_TEXTURE.to_le_bytes());
        tshift_item.extend_from_slice(&1.0f32.to_le_bytes());
        tshift_item.extend_from_slice(&0.5f32.to_le_bytes());
        let fname = b"river_mesh";
        tshift_item.extend_from_slice(&(fname.len() as i32).to_le_bytes());
        tshift_item.extend_from_slice(fname);
        push_chunk(&mut tshifts_body, CT_TSHIFT, &tshift_item);
        push_chunk(&mut scene_body, CT_TSHIFTS, &tshifts_body);

        let mut bin = Vec::new();
        push_chunk(&mut bin, CT_SCENE, &scene_body);

        assert_eq!(mission.open_bin(Some(&bin), 0), OPENBIN_OK);
        assert_eq!(mission.options.far_range, 420.0);
        assert_eq!(mission.scene.bg_color, Vec3::zero());
        let light = mission
            .scene
            .frames
            .get("lamp01")
            .and_then(|f| f.light.as_ref())
            .expect("light");
        // Version 4.05 < 5.10 -> I3DLIGHTMODE_LIGHTNESS added.
        assert_eq!(light.mode, 0x1 | I3DLIGHTMODE_LIGHTNESS);
        assert!((light.range_near - 0.1).abs() < 1e-6);
        assert!((light.range_far - 0.2).abs() < 1e-6);
        let late_sct = mission.scene.frames.get("late_sector").expect("sector");
        assert_eq!(late_sct.sector_lights, vec!["lamp01".to_string()]);
        assert_eq!(mission.tshift.elems.len(), 1);
    }

    #[test]
    fn open_bin_extended_chunks_and_defensive_bounds() {
        let mut scene_body = Vec::new();
        let mut ver = Vec::new();
        ver.extend_from_slice(&5i16.to_le_bytes());
        ver.extend_from_slice(&10i16.to_le_bytes());
        push_chunk(&mut scene_body, CT_VERSION, &ver);

        let mut backdrop = Vec::new();
        backdrop.extend_from_slice(&10.0f32.to_le_bytes());
        backdrop.extend_from_slice(&500.0f32.to_le_bytes());
        push_chunk(&mut scene_body, CT_BACKDROP_RANGE, &backdrop);

        let mut objects_body = Vec::new();
        // Model with extension replacement (.4ds -> .i3d)
        let mut mdl = Vec::new();
        push_chunk(&mut mdl, CT_FRAME_TYPE, &FRAME_MODEL.to_le_bytes());
        push_chunk(&mut mdl, CT_NAME, b"car01\0");
        push_chunk(&mut mdl, CT_MODEL, b"bolt_v8.4ds\0");
        push_chunk(&mut objects_body, CT_OBJECT, &mdl);

        // Sound with deferred area and CT_HIDDEN ignored for sounds
        let mut snd = Vec::new();
        push_chunk(&mut snd, CT_FRAME_TYPE, &FRAME_SOUND.to_le_bytes());
        push_chunk(&mut snd, CT_NAME, b"amb01\0");
        let mut sbody = Vec::new();
        push_chunk(&mut sbody, CT_NAME, b"city_loop.wav\0");
        push_chunk(&mut sbody, CT_SOUND_LOOP, &[]);
        push_chunk(&mut sbody, CT_SOUND_AREA, b"area_dock\0");
        push_chunk(&mut snd, CT_SOUND, &sbody);
        push_chunk(&mut snd, CT_HIDDEN, &[]);
        push_chunk(&mut objects_body, CT_OBJECT, &snd);

        // Area object with geometry
        let mut area = Vec::new();
        push_chunk(&mut area, CT_FRAME_TYPE, &FRAME_AREA.to_le_bytes());
        push_chunk(&mut area, CT_NAME, b"area_dock\0");
        let mut geom = Vec::new();
        geom.extend_from_slice(&3u32.to_le_bytes());
        push_vec3(&mut geom, Vec3::new(0.0, 0.0, 0.0));
        push_vec3(&mut geom, Vec3::new(1.0, 0.0, 0.0));
        push_vec3(&mut geom, Vec3::new(0.0, 1.0, 0.0));
        geom.extend_from_slice(&1u32.to_le_bytes());
        for idx in [0u16, 1, 2] {
            geom.extend_from_slice(&idx.to_le_bytes());
        }
        push_chunk(&mut area, CT_AREA, &geom);
        push_chunk(&mut objects_body, CT_OBJECT, &area);

        // Dummy for weather system
        let mut dum = Vec::new();
        push_chunk(&mut dum, CT_FRAME_TYPE, &FRAME_DUMMY.to_le_bytes());
        push_chunk(&mut dum, CT_NAME, b"rain_box\0");
        push_chunk(&mut objects_body, CT_OBJECT, &dum);

        push_chunk(&mut scene_body, CT_OBJECTS, &objects_body);

        // Actor referencing car01 + duplicate ignored
        let mut actors_body = Vec::new();
        for payload in [b"abc" as &[u8], b"def"] {
            let mut act = Vec::new();
            push_chunk(&mut act, CT_ACTOR_FRAME, b"car01\0");
            push_chunk(&mut act, CT_ACTOR_TYPE, &4i32.to_le_bytes());
            push_chunk(&mut act, CT_ACTOR_DATA, payload);
            push_chunk(&mut actors_body, CT_ACTOR, &act);
        }
        push_chunk(&mut scene_body, CT_ACTORS, &actors_body);

        // Weather dummies
        let mut wd = Vec::new();
        wd.extend_from_slice(&1i32.to_le_bytes());
        let wname = b"rain_box\0";
        wd.extend_from_slice(&(wname.len() as i32).to_le_bytes());
        wd.extend_from_slice(wname);
        push_chunk(&mut scene_body, CT_WEATHER_DUMMIES, &wd);

        // Scripts
        let mut scripts = Vec::new();
        push_chunk(&mut scripts, CT_SCRIPT, b"dim_flt 1\0");
        push_chunk(&mut scene_body, CT_SCRIPTS, &scripts);

        let mut bin = Vec::new();
        push_chunk(&mut bin, CT_SCENE, &scene_body);

        let mut mission = Mission::new();
        assert_eq!(mission.open_bin(Some(&bin), 0), OPENBIN_OK);
        assert_eq!(mission.scene.backdrop_far, 3000.0);
        assert_eq!(
            mission
                .scene
                .frames
                .get("car01")
                .and_then(|f| f.model_file.as_deref()),
            Some("bolt_v8.i3d")
        );
        // Sound remains on despite CT_HIDDEN, and deferred area is linked.
        let amb = mission.scene.frames.get("amb01").expect("sound");
        assert!(amb.on);
        assert!(amb.sound.as_ref().expect("props").looped);
        let dock = mission.scene.frames.get("area_dock").expect("area");
        assert_eq!(dock.area_sounds, vec!["amb01".to_string()]);
        assert_eq!(dock.area_verts.len(), 3);
        assert_eq!(dock.area_faces, vec![0, 1, 2]);
        assert_eq!(mission.actors.len(), 1);
        assert_eq!(mission.actors[0].payload, b"abc");
        assert_eq!(mission.scene.weather_dummies, vec!["rain_box".to_string()]);
        assert_eq!(mission.programs.len(), 1);

        // Malformed NaN float in CT_CAMERA_FOV is rejected cleanly.
        let mut bad_scene = Vec::new();
        push_chunk(&mut bad_scene, CT_CAMERA_FOV, &f32::NAN.to_le_bytes());
        let mut bad_bin = Vec::new();
        push_chunk(&mut bad_bin, CT_SCENE, &bad_scene);
        assert_eq!(mission.open_bin(Some(&bad_bin), 0), OPENBIN_CORRUPTED);
    }

    #[test]
    fn seagull_degenerate_ray_and_rmorf_chain() {
        let mut flock = SeagullFlock::new();
        flock.gulls.push(SeagullUnit {
            world_pos: Vec3::zero(),
            state: SEAGULL_FLYING,
            ..SeagullUnit::default()
        });
        assert!(!flock.hit(HIT_SHOT, Vec3::zero(), Vec3::zero()));
        assert_eq!(flock.gulls[0].state, SEAGULL_FLYING);

        // Multi-node rmorf list iterative destruction
        let mut head: Option<Box<RmorfSetRef>> = None;
        let mut raw = Vec::new();
        raw.extend_from_slice(&0i32.to_le_bytes());
        for _ in 0..5 {
            raw.extend_from_slice(&1u32.to_le_bytes());
        }
        for _ in 0..5 {
            assert_eq!(
                RmorfSetRef::load_raw_set(&mut head, &raw, |_| None),
                Some(24)
            );
        }
        let mut node = head.expect("chain");
        assert!(node.scalar_deleting_destroy(1));
        assert!(node.next.is_none());
    }

    #[test]
    fn regression_fstring_multibyte_specifier_no_panic() {
        let f1 = FString::format("pre%épost", &[]);
        assert_eq!(f1.as_str(), "prepost");

        let f2 = FString::format("pre%épost", &[FormatArg::Str("X")]);
        assert_eq!(f2.as_str(), "preXpost");

        let f3 = FString::format("a%04é%s", &[FormatArg::Int(7), FormatArg::Str("ok")]);
        assert_eq!(f3.as_str(), "a0007ok");
    }

    #[test]
    fn regression_rmorf_negative_count_and_deep_drop() {
        let mut head: Option<Box<RmorfSetRef>> = None;
        let mut bad_raw = Vec::new();
        bad_raw.extend_from_slice(&(-5i32).to_le_bytes());
        for _ in 0..5 {
            bad_raw.extend_from_slice(&1u32.to_le_bytes());
        }
        assert_eq!(
            RmorfSetRef::load_raw_set(&mut head, &bad_raw, |_| None),
            None
        );
        assert!(head.is_none());

        // Deep chain exceeding MAX_RMORF_SETS must destroy and drop iteratively without stack overflow.
        let mut chain: Option<Box<RmorfSetRef>> = None;
        for _ in 0..(MAX_RMORF_SETS + 100) {
            let prev = chain.take();
            chain = Some(Box::new(RmorfSetRef::with_next(prev)));
        }
        let mut root = chain.expect("deep chain");
        assert!(root.scalar_deleting_destroy(1));
        assert!(root.next.is_none());

        let mut drop_chain: Option<Box<RmorfSetRef>> = None;
        for _ in 0..(MAX_RMORF_SETS + 100) {
            let prev = drop_chain.take();
            drop_chain = Some(Box::new(RmorfSetRef::with_next(prev)));
        }
        drop(drop_chain);
    }

    #[test]
    fn regression_tshift_overflow_no_nan() {
        let mut elem = TShiftElem::init("water".to_string(), f32::MAX, f32::MIN, TSHIFT_TEXTURE);
        elem.u = f32::MAX;
        elem.v = f32::MIN;
        elem.tick(1.0);
        assert!(elem.u.is_finite());
        assert!(elem.v.is_finite());
        assert!(elem.mesh.u_ofs.is_finite());
        assert!(elem.mesh.v_ofs.is_finite());

        elem.u = f32::INFINITY;
        elem.v = f32::NEG_INFINITY;
        elem.u_speed = 0.25;
        elem.v_speed = -0.25;
        elem.tick(1.0);
        assert!(elem.u.is_finite());
        assert!(elem.v.is_finite());
    }

    #[test]
    fn regression_mission_open_bin_atomic_on_corruption() {
        let mut mission = Mission::new();
        mission.version = 5;
        mission.version_minor = 10;
        mission.unknown_0 = 42;
        mission.options.far_range = 123.0;
        mission.programs.push(b"existing".to_vec());

        // Build a stream that mutates version, mission_data, scripts, then corrupts on camera FOV.
        let mut bad_scene = Vec::new();
        let mut ver = Vec::new();
        ver.extend_from_slice(&9i16.to_le_bytes());
        ver.extend_from_slice(&99i16.to_le_bytes());
        push_chunk(&mut bad_scene, CT_VERSION, &ver);
        let mut md = Vec::new();
        md.extend_from_slice(&777i32.to_le_bytes());
        md.extend_from_slice(&888i32.to_le_bytes());
        push_chunk(&mut bad_scene, CT_MISSION_DATA, &md);
        let mut scripts = Vec::new();
        push_chunk(&mut scripts, CT_SCRIPT, b"corrupt_partial\0");
        push_chunk(&mut bad_scene, CT_SCRIPTS, &scripts);
        push_chunk(&mut bad_scene, CT_CAMERA_FOV, &f32::NAN.to_le_bytes());

        let mut bad_bin = Vec::new();
        push_chunk(&mut bad_bin, CT_SCENE, &bad_scene);

        assert_eq!(mission.open_bin(Some(&bad_bin), 0), OPENBIN_CORRUPTED);
        assert_eq!(mission.version, 5);
        assert_eq!(mission.version_minor, 10);
        assert_eq!(mission.unknown_0, 42);
        assert_eq!(mission.options.far_range, 123.0);
        assert!(mission.scene.frames.is_empty());
        assert!(mission.scene.camera.is_none());
        assert_eq!(mission.programs, vec![b"existing".to_vec()]);
    }
}
