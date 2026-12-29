#![forbid(unsafe_code)]
//! Remaining Game.exe Combat/Prop Actors Part B (Game.exe) - ported from mafia-re.
//!
//! Covers 43 non-STL Game.exe functions across `C_detector`, `C_door`,
//! `C_drop_in_weapon`, `C_grenade`, `C_irenka`, `C_smoke_trail`, `C_clock`,
//! `C_actor_shot`, `C_animations_machine_de_luxe` (`S_track`), `C_bridge`,
//! `C_web_node`, `S_vector`, and `C_human`.

// ---------------------------------------------------------------------------
// Constants matching Game.exe / LS3DF definitions
// ---------------------------------------------------------------------------

pub const PI: f32 = std::f32::consts::PI;
pub const MRG_ZERO: f32 = 1e-8;

pub const ACTOR_ACTOR: i32 = 1;
pub const ACTOR_DETECTOR: i32 = 5;
pub const ACTOR_DOOR: i32 = 6;
pub const ACTOR_GRENADE: i32 = 0x0e;
pub const ACTOR_SMOKE_TRAIL: i32 = 0x0f;
pub const ACTOR_BRIDGE: i32 = 0x14;
pub const ACTOR_IRENKA: i32 = 0x1f;
pub const ACTOR_ACTOR_SHOT: i32 = 0x21;
pub const ACTOR_CLOCK: i32 = 0x22;
pub const ACTOR_DROP_IN_WEAPON: i32 = 0x25;

pub const ACTSTATE_ACTIVE: i32 = 0;
pub const ACTSTATE_INACTIVE: i32 = 1;
pub const ACTSTATE_NONE: i32 = 2;

pub const GAMEITEM_NONE: i32 = 0;
pub const GAMEITEM_SPECIAL_ACTION: i32 = 1;

pub const DYNCOLL_OBB: u32 = 0x40;
pub const DYNCOLL_SPHERE: u32 = 0x42;

pub const DYNCOLLF_BOTTLE: u32 = 0x0000_0400;
pub const DYNCOLLF_PHTHING: u32 = 0x0000_0800;
pub const DYNCOLLF_BOX: u32 = 0x0000_1000;
pub const DYNCOLLF_DROPPED: u32 = 0x0008_0000;

pub const DOORF_IN_GAMEINIT: u32 = 0x01;
pub const DOORF_NO_COLL: u32 = 0x02;
pub const DOORF_NO_USE: u32 = 0x04;
pub const DOORF_SILENT: u32 = 0x08;
pub const DOORF_REVERSE: u32 = 0x10;
pub const DOORF_LOCKED: u32 = 0x20;
pub const DOORF_USING: u32 = 0x40;

pub const SOUND_BRIDGE_RAISE: u32 = 0x71;
pub const SOUND_BRIDGE_UP: u32 = 0x72;
pub const SOUND_BRIDGE_LOWER: u32 = 0x73;
pub const SOUND_BRIDGE_DOWN: u32 = 0x74;
pub const SOUND_BRIDGE_START: u32 = 0xb6;
pub const SOUND_BRIDGE_SIGNAL: u32 = 0xb5;

pub const PARNIKS: usize = 2;
pub const PARNIK_NO_ROUTE: i32 = 0xffff;

pub const HUMAN_ANIMSET_PANIC: i32 = 3;

pub const MAX_HIERARCHY_DEPTH: usize = 64;
pub const MAX_TRACK_KEYS: usize = 1_048_576;

pub type SoundName16 = [u8; 16];
pub type TrackName32 = [u8; 32];

fn copy_fixed_16(s: &str) -> SoundName16 {
    let mut buf = [0u8; 16];
    let bytes = s.as_bytes();
    let n = bytes.len().min(15);
    buf[..n].copy_from_slice(&bytes[..n]);
    buf
}

pub fn read_cstr_bytes(buf: &[u8]) -> &str {
    let end = buf.iter().position(|&b| b == 0).unwrap_or(buf.len());
    std::str::from_utf8(&buf[..end]).unwrap_or("")
}

// ---------------------------------------------------------------------------
// Math Primitives (S_vector2, S_vector, S_quat, S_matrix, BBox, BSphere)
// ---------------------------------------------------------------------------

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

    pub fn sub_vec(self, rhs: Self) -> Self {
        Self {
            x: self.x - rhs.x,
            y: self.y - rhs.y,
        }
    }

    pub fn scale(self, f: f32) -> Self {
        Self {
            x: self.x * f,
            y: self.y * f,
        }
    }

    pub fn square(self) -> f32 {
        self.x * self.x + self.y * self.y
    }

    pub fn magnitude(self) -> f32 {
        self.square().sqrt()
    }

    pub fn normalize(&mut self) {
        let len = self.magnitude();
        if len.is_finite() && len > MRG_ZERO {
            self.x /= len;
            self.y /= len;
        }
    }

    /// Mirrors `S_vector2::Intersection(p1, d1, p2, d2)` from `game/ai/road_web.h`.
    pub fn intersection(p1: Self, d1: Self, p2: Self, d2: Self) -> Option<Self> {
        if !p1.is_finite() || !d1.is_finite() || !p2.is_finite() || !d2.is_finite() {
            return None;
        }
        let cross = d1.x * d2.y - d1.y * d2.x;
        if !cross.is_finite() || cross.abs() < MRG_ZERO {
            return None;
        }
        let t = ((p1.y - p2.y) * d2.x - (p1.x - p2.x) * d2.y) / cross;
        if !t.is_finite() {
            return None;
        }
        let out = Self {
            x: p1.x + d1.x * t,
            y: p1.y + d1.y * t,
        };
        if out.is_finite() {
            Some(out)
        } else {
            None
        }
    }
}

/// 3D vector mirroring `S_vector` (`ls3df/I3D/I3d_math.h`).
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

    /// Port of `S_vector::operator*(const S_vector &)` (Game.exe RVA `0x15ab0`).
    /// Component-by-component product.
    pub fn mul_componentwise(&self, rhs: &Self) -> Self {
        Self {
            x: self.x * rhs.x,
            y: self.y * rhs.y,
            z: self.z * rhs.z,
        }
    }

    /// Port of `S_vector::operator==` (Game.exe RVA `0x17820`).
    /// Component-by-component IEEE equality.
    pub fn eq_components(&self, rhs: &Self) -> bool {
        self.x == rhs.x && self.y == rhs.y && self.z == rhs.z
    }

    pub fn add_vec(self, rhs: Self) -> Self {
        Self {
            x: self.x + rhs.x,
            y: self.y + rhs.y,
            z: self.z + rhs.z,
        }
    }

    pub fn sub_vec(self, rhs: Self) -> Self {
        Self {
            x: self.x - rhs.x,
            y: self.y - rhs.y,
            z: self.z - rhs.z,
        }
    }

    pub fn scale(self, f: f32) -> Self {
        Self {
            x: self.x * f,
            y: self.y * f,
            z: self.z * f,
        }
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

    pub fn square(self) -> f32 {
        self.x * self.x + self.y * self.y + self.z * self.z
    }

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

    /// Row-vector affine transform `self * m` (D3DMATRIX row-major convention).
    pub fn transform_matrix(self, m: &Mat4) -> Self {
        Self {
            x: self.x * m.m[0][0] + self.y * m.m[1][0] + self.z * m.m[2][0] + m.m[3][0],
            y: self.x * m.m[0][1] + self.y * m.m[1][1] + self.z * m.m[2][1] + m.m[3][1],
            z: self.x * m.m[0][2] + self.y * m.m[1][2] + self.z * m.m[2][2] + m.m[3][2],
        }
    }

    /// Row-vector linear transform (ignores translation row `m[3]`).
    pub fn transform_linear(self, m: &Mat4) -> Self {
        Self {
            x: self.x * m.m[0][0] + self.y * m.m[1][0] + self.z * m.m[2][0],
            y: self.x * m.m[0][1] + self.y * m.m[1][1] + self.z * m.m[2][1],
            z: self.x * m.m[0][2] + self.y * m.m[1][2] + self.z * m.m[2][2],
        }
    }
}

/// Quaternion mirroring `S_quat` (`ls3df/I3D/I3d_math.h`).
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

    /// Mirrors `S_quat::Make(const S_vector &axis, float angle)`.
    pub fn make(axis: Vec3, angle: f32) -> Self {
        if !axis.is_finite() || !angle.is_finite() {
            return Self::identity();
        }
        let half = angle * 0.5;
        let s = half.cos();
        let v = axis.scale(half.sin());
        let sq = v.x * v.x + v.y * v.y + v.z * v.z + s * s;
        if !sq.is_finite() || sq < MRG_ZERO {
            return Self::identity();
        }
        if (sq - 1.0).abs() < MRG_ZERO {
            return Self { s, v };
        }
        let inv = 1.0 / sq.sqrt();
        Self {
            s: s * inv,
            v: v.scale(inv),
        }
    }

    /// Mirrors `S_quat::operator*(const S_quat &q)`.
    pub fn mul_quat(self, q: Self) -> Self {
        let s = self.s * q.s - self.v.dot(q.v);
        let v =
            q.v.scale(self.s)
                .add_vec(self.v.scale(q.s))
                .add_vec(self.v.cross(q.v));
        Self { s, v }
    }

    /// Mirrors `S_quat::RotationMatrix()`.
    pub fn rotation_matrix(self) -> Mat4 {
        if !self.is_finite() || self.s.abs() >= 1.0 {
            return Mat4::identity();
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

    /// Mirrors `S_quat::SetDir(dir, roll)` for simple forward + roll orientations.
    pub fn from_dir(dir: Vec3, roll: f32) -> Self {
        if !dir.is_finite() || !roll.is_finite() {
            return Self::identity();
        }
        let len = dir.magnitude();
        if len < MRG_ZERO {
            return Self::identity();
        }
        let f = dir.scale(1.0 / len);
        let yaw = f.x.atan2(f.z);
        let pitch = (-f.y).clamp(-1.0, 1.0).asin();
        let q_yaw = Self::make(Vec3::new(0.0, 1.0, 0.0), yaw);
        let q_pitch = Self::make(Vec3::new(1.0, 0.0, 0.0), pitch);
        let q_roll = Self::make(Vec3::new(0.0, 0.0, 1.0), roll);
        q_yaw.mul_quat(q_pitch).mul_quat(q_roll)
    }
}

/// 4x4 row-major affine matrix mirroring `S_matrix`.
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

    pub const fn zero() -> Self {
        Self { m: [[0.0; 4]; 4] }
    }

    pub fn row3_vec(&self, row: usize) -> Vec3 {
        if row < 4 {
            Vec3::new(self.m[row][0], self.m[row][1], self.m[row][2])
        } else {
            Vec3::zero()
        }
    }

    pub fn set_row3_vec(&mut self, row: usize, v: Vec3) {
        if row < 4 {
            self.m[row][0] = v.x;
            self.m[row][1] = v.y;
            self.m[row][2] = v.z;
        }
    }

    pub fn with_zero_translation(&self) -> Self {
        let mut out = *self;
        out.m[3][0] = 0.0;
        out.m[3][1] = 0.0;
        out.m[3][2] = 0.0;
        out
    }

    pub fn mul_mat(&self, rhs: &Self) -> Self {
        let mut out = Self::zero();
        for i in 0..4 {
            for j in 0..4 {
                out.m[i][j] = self.m[i][0] * rhs.m[0][j]
                    + self.m[i][1] * rhs.m[1][j]
                    + self.m[i][2] * rhs.m[2][j]
                    + self.m[i][3] * rhs.m[3][j];
            }
        }
        out
    }

    /// Mirrors `S_matrix::Inverse` (3x3 cofactor inverse + negated transformed origin).
    pub fn invert(&mut self) -> bool {
        let mat = self.m;
        if !mat.iter().flatten().all(|v| v.is_finite()) {
            *self = Self::identity();
            return false;
        }
        let c00 = mat[1][1] * mat[2][2] - mat[2][1] * mat[1][2];
        let c10 = mat[2][2] * mat[1][0] - mat[2][0] * mat[1][2];
        let c20 = mat[2][1] * mat[1][0] - mat[1][1] * mat[2][0];
        let det = mat[0][0] * c00 - c10 * mat[0][1] + c20 * mat[0][2];
        if !det.is_finite() || det.abs() < MRG_ZERO {
            *self = Self::identity();
            return false;
        }
        let inv_det = 1.0 / det;
        if !inv_det.is_finite() {
            *self = Self::identity();
            return false;
        }
        let mut out = Self::identity();
        out.m[0][0] = c00 * inv_det;
        out.m[0][1] = -(mat[0][1] * mat[2][2] - mat[2][1] * mat[0][2]) * inv_det;
        out.m[0][2] = (mat[0][1] * mat[1][2] - mat[1][1] * mat[0][2]) * inv_det;

        out.m[1][0] = -c10 * inv_det;
        out.m[1][1] = (mat[0][0] * mat[2][2] - mat[2][0] * mat[0][2]) * inv_det;
        out.m[1][2] = -(mat[0][0] * mat[1][2] - mat[1][0] * mat[0][2]) * inv_det;

        out.m[2][0] = c20 * inv_det;
        out.m[2][1] = -(mat[0][0] * mat[2][1] - mat[2][0] * mat[0][1]) * inv_det;
        out.m[2][2] = (mat[0][0] * mat[1][1] - mat[1][0] * mat[0][1]) * inv_det;

        out.m[3][0] =
            -(mat[3][0] * out.m[0][0] + mat[3][1] * out.m[1][0] + mat[3][2] * out.m[2][0]);
        out.m[3][1] =
            -(mat[3][0] * out.m[0][1] + mat[3][1] * out.m[1][1] + mat[3][2] * out.m[2][1]);
        out.m[3][2] =
            -(mat[3][0] * out.m[0][2] + mat[3][1] * out.m[1][2] + mat[3][2] * out.m[2][2]);
        out.m[3][3] = 1.0;

        if !out.m.iter().flatten().all(|v| v.is_finite()) {
            *self = Self::identity();
            return false;
        }

        *self = out;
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

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct BVolume {
    pub bbox: BBox,
    pub bsphere: BSphere,
}

// ---------------------------------------------------------------------------
// Scene, Frame, Collision Grid, and Using-Object Registry
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EnumRet {
    Ok,
    SkipChildren,
    Cancel,
}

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
    Model,
}

#[derive(Debug, Clone, PartialEq)]
pub struct FrameNode {
    pub id: usize,
    pub name: String,
    pub property: String,
    pub frame_type: FrameType,
    pub parent: Option<usize>,
    pub pos: Vec3,
    pub rot: Quat,
    pub scale: Vec3,
    pub world_matrix: Mat4,
    pub hr_bvolume: BVolume,
    pub on: bool,
    pub ref_count: u32,
    pub released: bool,
    pub model_asset: Option<String>,
    pub actor_bound: Option<u64>,
    pub sector_id: Option<usize>,
}

impl FrameNode {
    pub fn new(id: usize, name: &str, frame_type: FrameType) -> Self {
        Self {
            id,
            name: name.to_string(),
            property: String::new(),
            frame_type,
            parent: None,
            pos: Vec3::zero(),
            rot: Quat::identity(),
            scale: Vec3::new(1.0, 1.0, 1.0),
            world_matrix: Mat4::identity(),
            hr_bvolume: BVolume::default(),
            on: true,
            ref_count: 1,
            released: false,
            model_asset: None,
            actor_bound: None,
            sector_id: None,
        }
    }

    pub fn world_pos(&self) -> Vec3 {
        self.world_matrix.row3_vec(3)
    }

    pub fn compute_local_matrix(&self) -> Mat4 {
        let mut r = self.rot.rotation_matrix();
        for j in 0..3 {
            r.m[0][j] *= self.scale.x;
            r.m[1][j] *= self.scale.y;
            r.m[2][j] *= self.scale.z;
        }
        r.set_row3_vec(3, self.pos);
        r
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct GameItem {
    pub id: i32,
    pub ammo_loaded: i32,
    pub ammo_hidden: i32,
    pub has_using_object: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct UsingObject {
    pub handle: u64,
    pub pos: Vec3,
    pub radius_sq: f32,
    pub flags: u32,
    pub frame_id: Option<usize>,
    pub actor_id: Option<u64>,
    pub sector_id: Option<usize>,
    pub item: GameItem,
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct DynCollObject {
    pub handle: u64,
    pub coll_type: u32,
    pub flags: u32,
    pub bsphere: BSphere,
    pub bbox: BBox,
    pub matrix: Mat4,
    pub inv_matrix: Mat4,
    pub frame_id: Option<usize>,
    pub owner_id: Option<u64>,
}

#[derive(Debug)]
pub struct SceneState {
    pub frames: Vec<FrameNode>,
    pub dyn_colls: Vec<DynCollObject>,
    pub using_objects: Vec<UsingObject>,
    pub primary_sector: Option<usize>,
    pub global_actor_refs: i32,
    pub next_handle: u64,
    pub dyn_erase_log: Vec<u64>,
    pub dyn_update_log: Vec<u64>,
}

impl Default for SceneState {
    fn default() -> Self {
        Self::new()
    }
}

impl SceneState {
    pub fn new() -> Self {
        Self {
            frames: Vec::new(),
            dyn_colls: Vec::new(),
            using_objects: Vec::new(),
            primary_sector: None,
            global_actor_refs: 0,
            next_handle: 1,
            dyn_erase_log: Vec::new(),
            dyn_update_log: Vec::new(),
        }
    }

    pub fn alloc_handle(&mut self) -> u64 {
        if self.next_handle == 0 {
            self.next_handle = 1;
        }
        let h = self.next_handle;
        self.next_handle = self.next_handle.wrapping_add(1).max(1);
        h
    }

    pub fn create_frame(&mut self, name: &str, frame_type: FrameType) -> usize {
        let id = self.frames.len();
        self.frames.push(FrameNode::new(id, name, frame_type));
        id
    }

    pub fn frame(&self, id: usize) -> Option<&FrameNode> {
        self.frames.get(id)
    }

    pub fn frame_mut(&mut self, id: usize) -> Option<&mut FrameNode> {
        self.frames.get_mut(id)
    }

    pub fn link_frame(&mut self, id: usize, parent: Option<usize>) {
        if let Some(f) = self.frames.get_mut(id) {
            f.parent = parent;
        }
    }

    pub fn release_frame(&mut self, id: usize) {
        if let Some(f) = self.frames.get_mut(id) {
            f.ref_count = f.ref_count.saturating_sub(1);
            if f.ref_count == 0 {
                f.released = true;
            }
        }
    }

    pub fn update_frame(&mut self, id: usize) {
        let local = match self.frames.get(id) {
            Some(f) => f.compute_local_matrix(),
            None => return,
        };
        let mut world = local;
        let mut cur_parent = self.frames.get(id).and_then(|f| f.parent);
        let mut depth = 0usize;
        while let Some(pid) = cur_parent {
            if depth >= MAX_HIERARCHY_DEPTH {
                break;
            }
            depth += 1;
            if let Some(parent_node) = self.frames.get(pid) {
                world = world.mul_mat(&parent_node.compute_local_matrix());
                cur_parent = parent_node.parent;
            } else {
                break;
            }
        }
        if let Some(f) = self.frames.get_mut(id) {
            f.world_matrix = world;
        }
    }

    pub fn set_frame_sector(&mut self, id: usize) {
        let sector = self.primary_sector;
        if let Some(f) = self.frames.get_mut(id) {
            f.sector_id = sector;
            if sector.is_some() {
                f.parent = sector;
            }
        }
    }

    pub fn open_model(&mut self, frame_id: usize, asset_name: &str) {
        if let Some(f) = self.frames.get_mut(frame_id) {
            f.model_asset = Some(asset_name.to_string());
        }
    }

    pub fn dyn_insert(&mut self, coll: DynCollObject) {
        if let Some(existing) = self.dyn_colls.iter_mut().find(|c| c.handle == coll.handle) {
            *existing = coll;
        } else {
            self.dyn_colls.push(coll);
        }
    }

    pub fn dyn_update(&mut self, coll: &DynCollObject) {
        self.dyn_update_log.push(coll.handle);
        if let Some(existing) = self.dyn_colls.iter_mut().find(|c| c.handle == coll.handle) {
            *existing = *coll;
        }
    }

    pub fn dyn_erase(&mut self, handle: u64) {
        self.dyn_erase_log.push(handle);
        self.dyn_colls.retain(|c| c.handle != handle);
    }

    pub fn has_dyn_coll(&self, handle: u64) -> bool {
        self.dyn_colls.iter().any(|c| c.handle == handle)
    }

    pub fn add_using_object(&mut self, obj: UsingObject) {
        if let Some(existing) = self
            .using_objects
            .iter_mut()
            .find(|u| u.handle == obj.handle)
        {
            *existing = obj;
        } else {
            self.using_objects.push(obj);
        }
    }

    pub fn del_using_object(&mut self, handle: u64) {
        self.using_objects.retain(|u| u.handle != handle);
    }

    pub fn has_using_object(&self, handle: u64) -> bool {
        self.using_objects.iter().any(|u| u.handle == handle)
    }
}

// ---------------------------------------------------------------------------
// Base Actor State (C_actor, C_bottle, C_PhThing)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
pub struct ActorBase {
    pub actor_id: u64,
    pub actor_type: i32,
    pub subtype: i32,
    pub act_state: i32,
    pub act_flags: u32,
    pub ref_count: i32,
    pub net_direct: bool,
    pub from_mission: bool,
    pub not_saved: bool,
    pub unknown_6d: bool,
    pub own_frame: bool,
    pub frame_id: Option<usize>,
    pub saved_parent: Option<usize>,
    pub saved_pos: Vec3,
    pub saved_rot: Quat,
    pub saved_on: bool,
    pub frame_actor_set: bool,
    pub destroyed: bool,
}

impl ActorBase {
    pub fn new(actor_type: i32) -> Self {
        Self {
            actor_id: 0,
            actor_type,
            subtype: 1,
            act_state: ACTSTATE_ACTIVE,
            act_flags: 0,
            ref_count: 1,
            net_direct: false,
            from_mission: false,
            not_saved: false,
            unknown_6d: false,
            own_frame: false,
            frame_id: None,
            saved_parent: None,
            saved_pos: Vec3::zero(),
            saved_rot: Quat::identity(),
            saved_on: true,
            frame_actor_set: false,
            destroyed: false,
        }
    }

    pub fn game_init(&mut self, scene: &mut SceneState) {
        self.act_state = ACTSTATE_ACTIVE;
        self.not_saved = self.actor_type == ACTOR_ACTOR;
        if let Some(fid) = self.frame_id {
            if let Some(f) = scene.frame_mut(fid) {
                self.saved_parent = f.parent;
                self.saved_pos = f.pos;
                self.saved_rot = f.rot;
                self.saved_on = f.on;
                if f.actor_bound.is_some() {
                    self.frame_actor_set = false;
                } else {
                    self.frame_actor_set = true;
                    f.actor_bound = Some(self.actor_id);
                }
            }
        }
    }

    pub fn game_done(&mut self, scene: &mut SceneState) {
        let Some(fid) = self.frame_id else {
            return;
        };
        if let Some(f) = scene.frame_mut(fid) {
            f.on = true;
            f.parent = self.saved_parent;
            f.pos = self.saved_pos;
            f.rot = self.saved_rot;
        }
        scene.update_frame(fid);
        if let Some(f) = scene.frame_mut(fid) {
            f.on = self.saved_on;
            if self.frame_actor_set {
                f.actor_bound = None;
            }
        }
    }

    pub fn destroy(&mut self, scene: &mut SceneState) {
        if !self.destroyed {
            scene.global_actor_refs = scene.global_actor_refs.saturating_sub(1);
            if self.own_frame {
                if let Some(fid) = self.frame_id {
                    scene.release_frame(fid);
                }
            }
            self.destroyed = true;
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct BottleBase {
    pub base: ActorBase,
    pub pos: Vec3,
    pub dir: Vec3,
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
    pub hit_actor: Option<u64>,
    pub level_only: bool,
}

impl BottleBase {
    pub fn new(actor_type: i32) -> Self {
        let mut base = ActorBase::new(actor_type);
        base.unknown_6d = true;
        Self {
            base,
            pos: Vec3::zero(),
            dir: Vec3::new(0.0, 0.0, 1.0),
            move_dir: Vec3::zero(),
            speed: 0.0,
            fall_speed: 0.0,
            set_states: true,
            bounce: 0.4,
            hit_normal: Vec3::zero(),
            rot_axis: Vec3::new(0.0, 1.0, 0.0),
            radius: 0.0,
            axis: Vec3::new(0.0, 1.0, 0.0),
            coll: DynCollObject::default(),
            use_coll: true,
            bounces: 0,
            hit: false,
            start_pos: Vec3::zero(),
            start_motion: Vec3::zero(),
            start_fall_speed: 0.0,
            unknown_124: 0,
            moving: true,
            hit_material: 0,
            hit_actor: None,
            level_only: false,
        }
    }

    pub fn game_init(&mut self, scene: &mut SceneState) {
        self.base.game_init(scene);
        self.speed = 0.0;
        self.fall_speed = 0.0;
        self.hit_normal = Vec3::zero();
        self.set_states = true;
        self.bounces = 0;
        self.hit = false;
        self.hit_material = 0;
        self.hit_actor = None;
        self.bounce = 0.4;
        self.level_only = false;
        if let Some(fid) = self.base.frame_id {
            if let Some(f) = scene.frame(fid) {
                let size = f.hr_bvolume.bbox.max.sub_vec(f.hr_bvolume.bbox.min);
                self.radius = f.scale.mul_componentwise(&size).magnitude() * 0.5;
                let rot_m = f.world_matrix.with_zero_translation();
                self.axis = Vec3::new(0.0, 1.0, 0.0).transform_linear(&rot_m);
            }
        }
        if self.use_coll {
            let handle = if self.coll.handle == 0 {
                scene.alloc_handle()
            } else {
                self.coll.handle
            };
            self.coll = DynCollObject {
                handle,
                coll_type: DYNCOLL_SPHERE,
                flags: DYNCOLLF_BOTTLE,
                bsphere: BSphere {
                    pos: self.pos,
                    radius: self.radius,
                },
                bbox: BBox::default(),
                matrix: Mat4::identity(),
                inv_matrix: Mat4::identity(),
                frame_id: self.base.frame_id,
                owner_id: Some(self.base.actor_id),
            };
            scene.dyn_insert(self.coll);
        }
        self.start_pos = self.pos;
        self.start_motion = self.move_dir.scale(self.speed);
        self.start_fall_speed = self.fall_speed;
        self.unknown_124 = 0;
        self.base.act_state = ACTSTATE_INACTIVE;
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct SurrAct {
    pub pos: Vec3,
    pub actor_id: u64,
    pub time: i32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct PhThingBase {
    pub base: ActorBase,
    pub thing_type: i32,
    pub width: f32,
    pub radius: f32,
    pub gravity: f32,
    pub max_step: f32,
    pub pos: Vec3,
    pub dir_x: Vec3,
    pub dir_y: Vec3,
    pub dir: Vec3,
    pub matrix: Mat4,
    pub inv_matrix: Mat4,
    pub rot_matrix: Mat4,
    pub inv_rot_matrix: Mat4,
    pub velocity: Vec3,
    pub rot_velocity: Vec3,
    pub contact_normal: Vec3,
    pub has_center_offset: bool,
    pub hit_sound: i32,
    pub material: i32,
    pub center_offset: Vec3,
    pub center: Vec3,
    pub hit_sound_restart: bool,
    pub spring_force: f32,
    pub rest_time: f32,
    pub contact_pos: Vec3,
    pub rest_limit: f32,
    pub still_time: i32,
    pub rest_pos: Vec3,
    pub hit_index: i32,
    pub hit_impulse: f32,
    pub hit_sound_time: u32,
    pub time_scale: f32,
    pub wake_resets_rest: bool,
    pub sound_frame: Option<usize>,
    pub coll: DynCollObject,
    pub surr_acts: Vec<SurrAct>,
}

impl PhThingBase {
    pub fn new(actor_type: i32) -> Self {
        Self {
            base: ActorBase::new(actor_type),
            thing_type: 0,
            width: 0.0,
            radius: 0.0,
            gravity: 10.0,
            max_step: 0.028,
            pos: Vec3::zero(),
            dir_x: Vec3::new(1.0, 0.0, 0.0),
            dir_y: Vec3::new(0.0, 1.0, 0.0),
            dir: Vec3::new(0.0, 0.0, 1.0),
            matrix: Mat4::identity(),
            inv_matrix: Mat4::identity(),
            rot_matrix: Mat4::identity(),
            inv_rot_matrix: Mat4::identity(),
            velocity: Vec3::zero(),
            rot_velocity: Vec3::zero(),
            contact_normal: Vec3::new(0.0, 1.0, 0.0),
            has_center_offset: false,
            hit_sound: -1,
            material: -1,
            center_offset: Vec3::zero(),
            center: Vec3::zero(),
            hit_sound_restart: true,
            spring_force: 0.0,
            rest_time: 0.0,
            contact_pos: Vec3::zero(),
            rest_limit: 0.6,
            still_time: 0,
            rest_pos: Vec3::zero(),
            hit_index: 0,
            hit_impulse: 0.0,
            hit_sound_time: 0,
            time_scale: 1.0,
            wake_resets_rest: true,
            sound_frame: None,
            coll: DynCollObject::default(),
            surr_acts: Vec::new(),
        }
    }

    pub fn game_init(&mut self, scene: &mut SceneState) {
        self.base.game_init(scene);
        if let Some(fid) = self.base.frame_id {
            if let Some(f) = scene.frame(fid) {
                self.matrix = f.world_matrix;
                self.inv_matrix = self.matrix;
                self.inv_matrix.invert();
                self.rot_matrix = self.matrix.with_zero_translation();
                self.inv_rot_matrix = self.inv_matrix.with_zero_translation();
                self.dir_x = self.matrix.row3_vec(0);
                self.dir_y = self.matrix.row3_vec(1);
                self.dir = self.matrix.row3_vec(2);
                self.pos = f.world_pos();
                let bbox = f.hr_bvolume.bbox;
                let sq = bbox.max.square().max(bbox.min.square());
                let sphere_radius = if !sq.is_finite() || sq < MRG_ZERO {
                    0.0
                } else if (sq - 1.0).abs() < MRG_ZERO {
                    1.0
                } else {
                    sq.sqrt()
                };
                let handle = if self.coll.handle == 0 {
                    scene.alloc_handle()
                } else {
                    self.coll.handle
                };
                self.coll = DynCollObject {
                    handle,
                    coll_type: DYNCOLL_OBB,
                    flags: DYNCOLLF_PHTHING,
                    bsphere: BSphere {
                        pos: self.pos,
                        radius: sphere_radius,
                    },
                    bbox,
                    matrix: self.matrix,
                    inv_matrix: self.inv_matrix,
                    frame_id: Some(fid),
                    owner_id: Some(self.base.actor_id),
                };
                scene.dyn_insert(self.coll);
                scene.dyn_update(&self.coll);
            }
        }
        if self.has_center_offset {
            self.center = self.center_offset.transform_matrix(&self.matrix);
        } else {
            self.center = self.pos;
        }
        self.spring_force = 0.0;
        self.rot_velocity = Vec3::zero();
        self.rest_time = 0.0;
        self.contact_pos = Vec3::zero();
        self.rest_limit = 0.6;
        self.still_time = 0;
        self.rest_pos = self.pos;
        let snd_id = scene.create_frame("phthing_sound", FrameType::Sound);
        let primary = scene.primary_sector;
        if let Some(sf) = scene.frame_mut(snd_id) {
            sf.parent = primary;
            sf.pos = Vec3::zero();
        }
        self.sound_frame = Some(snd_id);
        self.hit_index = 0;
        self.hit_impulse = 0.0;
        self.hit_sound_time = 0;
        self.time_scale = 1.0;
        self.wake_resets_rest = true;
        if self.velocity.square() < 0.01 {
            self.base.act_state = ACTSTATE_INACTIVE;
        }
    }

    pub fn game_done(&mut self, scene: &mut SceneState) {
        self.base.game_done(scene);
        if let Some(snd_id) = self.sound_frame.take() {
            scene.release_frame(snd_id);
        }
        if self.coll.handle != 0 {
            scene.dyn_erase(self.coll.handle);
        }
        self.surr_acts.clear();
    }
}

// ---------------------------------------------------------------------------
// 1. C_detector (3 functions: 0x33620, 0x33ae0, 0x33b80)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
pub struct Detector {
    pub base: ActorBase,
    pub human_types: i32,
    pub signal: bool,
    pub wait_for_use: bool,
    pub wait_for_hit: bool,
    pub dyn_colls: bool,
    pub using_object: UsingObject,
    pub colls: Vec<u64>,
    pub coll_matrices: Vec<Mat4>,
    pub coll_inv_matrices: Vec<Mat4>,
    pub num_colls: i32,
}

impl Default for Detector {
    fn default() -> Self {
        Self::new()
    }
}

impl Detector {
    pub fn new() -> Self {
        Self {
            base: ActorBase::new(ACTOR_DETECTOR),
            human_types: 0,
            signal: false,
            wait_for_use: false,
            wait_for_hit: false,
            dyn_colls: false,
            using_object: UsingObject::default(),
            colls: Vec::new(),
            coll_matrices: Vec::new(),
            coll_inv_matrices: Vec::new(),
            num_colls: 0,
        }
    }

    /// Port of `C_detector::S_hlp::cbDummyCount` (Game.exe RVA `0x33620`).
    /// Increments `det.num_colls` for every dummy frame whose property begins with `"DYNB"`.
    pub fn cb_dummy_count(frm: &FrameNode, det: Option<&mut Detector>) -> EnumRet {
        let Some(detector) = det else {
            return EnumRet::Ok;
        };
        let prop = frm.property.as_bytes();
        if prop.len() >= 4 && &prop[..4] == b"DYNB" {
            detector.num_colls = detector.num_colls.saturating_add(1);
        }
        EnumRet::Ok
    }

    /// Port of `C_detector::EraseColls` (Game.exe RVA `0x33ae0`).
    /// Erases dynamic collisions in reverse order and clears collision arrays.
    pub fn erase_colls(&mut self, scene: &mut SceneState) {
        let count = self.num_colls.max(0) as usize;
        let limit = count.min(self.colls.len());
        for i in (0..limit).rev() {
            let handle = self.colls[i];
            if handle != 0 {
                scene.dyn_erase(handle);
            }
        }
        self.num_colls = 0;
        self.colls.clear();
        self.coll_matrices.clear();
        self.coll_inv_matrices.clear();
    }

    /// Port of `C_detector::CreateUO` (Game.exe RVA `0x33b80`).
    /// Registers a `GAMEITEM_SPECIAL_ACTION` using object at the detector frame,
    /// optionally resolving its enclosing `FRAME_SECTOR`, and sets the actor inactive.
    pub fn create_uo(&mut self, scene: &mut SceneState, action: i32, in_sector: bool) {
        let Some(fid) = self.base.frame_id else {
            return;
        };
        let world_pos = match scene.frame(fid) {
            Some(f) => f.world_pos(),
            None => return,
        };
        let handle = if self.using_object.handle == 0 {
            scene.alloc_handle()
        } else {
            self.using_object.handle
        };
        let mut sector_id = None;
        if in_sector {
            let mut cur = Some(fid);
            let mut depth = 0usize;
            while let Some(cid) = cur {
                if depth >= MAX_HIERARCHY_DEPTH {
                    break;
                }
                depth += 1;
                if let Some(node) = scene.frame(cid) {
                    if node.frame_type == FrameType::Sector {
                        sector_id = Some(cid);
                        break;
                    }
                    cur = node.parent;
                } else {
                    break;
                }
            }
        }
        self.using_object = UsingObject {
            handle,
            pos: world_pos,
            radius_sq: 1.5,
            flags: 0,
            frame_id: None,
            actor_id: Some(self.base.actor_id),
            sector_id,
            item: GameItem {
                id: GAMEITEM_SPECIAL_ACTION,
                ammo_loaded: action,
                ammo_hidden: 0,
                has_using_object: true,
            },
        };
        scene.add_using_object(self.using_object);
        self.wait_for_use = true;
        self.base.act_state = ACTSTATE_INACTIVE;
    }
}

// ---------------------------------------------------------------------------
// 2. C_door (6 functions: 0x39290, 0x3ad60, 0x3add0, 0x3b810, 0x39370, 0x7b790)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DoorState {
    Open = 0,
    #[default]
    Closed = 1,
    Opening = 2,
    Closing = 3,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Door {
    pub base: ActorBase,
    pub state: DoorState,
    pub angle: f32,
    pub coll: DynCollObject,
    pub inv_matrix: Mat4,
    pub rot: Quat,
    pub door_flags: u32,
    pub linked: Option<u64>,
    pub master: Option<u64>,
    pub passive: bool,
    pub open_away: bool,
    pub reverse: bool,
    pub max_angle: f32,
    pub open: bool,
    pub locked: bool,
    pub open_speed: f32,
    pub close_speed: f32,
    pub open_sound: SoundName16,
    pub close_sound: SoundName16,
    pub lock_sound: SoundName16,
    pub lock_sound_time: u32,
    pub in_omni_sector: bool,
    pub normal: Vec3,
    pub leaf_end: Vec3,
    pub using_object: UsingObject,
}

impl Default for Door {
    fn default() -> Self {
        Self::new()
    }
}

impl Door {
    /// Port of `C_door::C_door` (Game.exe RVA `0x39290`).
    /// Wooden door defaults: quarter turn (`PI / 2`), open/close speed `0.004`,
    /// wood sounds `"d_woodop.wav"`, `"d_woodcl.wav"`, `"d_woodlo.wav"`.
    pub fn new() -> Self {
        Self {
            base: ActorBase::new(ACTOR_DOOR),
            state: DoorState::Closed,
            angle: 0.0,
            coll: DynCollObject::default(),
            inv_matrix: Mat4::identity(),
            rot: Quat::identity(),
            door_flags: 0,
            linked: None,
            master: None,
            passive: false,
            open_away: true,
            reverse: false,
            max_angle: PI / 2.0,
            open: false,
            locked: false,
            open_speed: 0.004,
            close_speed: 0.004,
            open_sound: copy_fixed_16("d_woodop.wav"),
            close_sound: copy_fixed_16("d_woodcl.wav"),
            lock_sound: copy_fixed_16("d_woodlo.wav"),
            lock_sound_time: 0,
            in_omni_sector: false,
            normal: Vec3::zero(),
            leaf_end: Vec3::zero(),
            using_object: UsingObject::default(),
        }
    }

    /// Port of `C_door::scalar deleting destructor` (Game.exe RVA `0x39370`).
    /// Runs destructor cleanup and returns whether caller requested deallocation (`flags & 1`).
    pub fn scalar_deleting_destructor(&mut self, scene: &mut SceneState, flags: u32) -> bool {
        self.base.destroy(scene);
        (flags & 1) != 0
    }

    /// Port of `C_door::GameDone` (Game.exe RVA `0x3ad60`).
    /// Restores base actor frame state, removes using object & collision if active,
    /// and restores initial `locked` and `reverse` flags captured at `GameInit`.
    pub fn game_done(&mut self, scene: &mut SceneState) {
        self.base.game_done(scene);
        if (self.door_flags & DOORF_NO_USE) == 0 && self.using_object.handle != 0 {
            scene.del_using_object(self.using_object.handle);
        }
        if (self.door_flags & DOORF_NO_COLL) == 0 && self.coll.handle != 0 {
            scene.dyn_erase(self.coll.handle);
        }
        self.locked = (self.door_flags & DOORF_LOCKED) != 0;
        self.reverse = (self.door_flags & DOORF_REVERSE) != 0;
    }

    /// Port of `C_door::EnableUsingObject` (Game.exe RVA `0x3add0`).
    /// Registers or unregisters the door's using object unless `DOORF_NO_USE` is set.
    pub fn enable_using_object(&mut self, scene: &mut SceneState, enable: bool) {
        if (self.door_flags & DOORF_NO_USE) != 0 {
            return;
        }
        if enable {
            if (self.door_flags & DOORF_USING) == 0 {
                if self.using_object.handle == 0 {
                    self.using_object.handle = scene.alloc_handle();
                }
                scene.add_using_object(self.using_object);
                self.door_flags |= DOORF_USING;
            }
        } else if (self.door_flags & DOORF_USING) != 0 {
            scene.del_using_object(self.using_object.handle);
            self.door_flags &= !DOORF_USING;
        }
    }

    /// Shared helper mirroring inline `C_door::TurnFrame`.
    pub fn turn_frame(&mut self, scene: &mut SceneState) {
        let Some(fid) = self.base.frame_id else {
            return;
        };
        let current_world = match scene.frame(fid) {
            Some(f) => f.world_matrix,
            None => return,
        };
        let mut axis = Vec3::new(0.0, 1.0, 0.0);
        if self.reverse {
            axis = axis.scale(-1.0);
        }
        let rot_only = current_world.with_zero_translation();
        axis = axis.transform_linear(&rot_only);
        let q = self.rot.mul_quat(Quat::make(axis, self.angle));
        if let Some(f) = scene.frame_mut(fid) {
            f.rot = q;
        }
        scene.update_frame(fid);
        if (self.door_flags & DOORF_NO_COLL) == 0 {
            if let Some(f) = scene.frame(fid) {
                let updated = f.world_matrix;
                self.inv_matrix = updated;
                self.inv_matrix.invert();
                self.coll.matrix = updated;
                self.coll.inv_matrix = self.inv_matrix;
                self.coll.bsphere.pos = f.hr_bvolume.bsphere.pos.transform_matrix(&updated);
                scene.dyn_update(&self.coll);
            }
        }
    }

    /// Port of `C_door::SetOpenAngle` (Game.exe RVA `0x3b810`).
    /// Sets `angle = open * max_angle`, marks state `DoorState::Open`, and turns the frame.
    pub fn set_open_angle(&mut self, scene: &mut SceneState, open: f32) {
        if !open.is_finite() || !self.max_angle.is_finite() {
            return;
        }
        self.angle = open * self.max_angle;
        self.state = DoorState::Open;
        self.turn_frame(scene);
    }

    /// Port of `C_door::GetState` (Game.exe RVA `0x7b790`).
    pub fn get_state(&self) -> DoorState {
        self.state
    }
}

// ---------------------------------------------------------------------------
// 3. C_drop_in_weapon (5 functions: 0x435b0, 0x43640, 0x43870, 0x43950, 0x43620)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
pub struct DropInWeapon {
    pub phys: PhThingBase,
    pub item: GameItem,
    pub using_object: UsingObject,
}

impl Default for DropInWeapon {
    fn default() -> Self {
        Self::new()
    }
}

impl DropInWeapon {
    /// Port of `C_drop_in_weapon::C_drop_in_weapon` (Game.exe RVA `0x435b0`).
    pub fn new() -> Self {
        Self {
            phys: PhThingBase::new(ACTOR_DROP_IN_WEAPON),
            item: GameItem::default(),
            using_object: UsingObject::default(),
        }
    }

    /// Port of `C_drop_in_weapon::~C_drop_in_weapon` (Game.exe RVA `0x43640`).
    pub fn destroy(&mut self, scene: &mut SceneState) {
        self.phys.surr_acts.clear();
        self.phys.base.destroy(scene);
    }

    /// Port of `C_drop_in_weapon::scalar deleting destructor` (Game.exe RVA `0x43620`).
    pub fn scalar_deleting_destructor(&mut self, scene: &mut SceneState, flags: u32) -> bool {
        self.destroy(scene);
        (flags & 1) != 0
    }

    /// Port of `C_drop_in_weapon::GameInit` (Game.exe RVA `0x43870`).
    /// Runs `C_PhThing::GameInit`, sets `DYNCOLLF_DROPPED`, and if `item.id > GAMEITEM_NONE`
    /// registers a pickup using object 0.4 m above the frame's world position.
    pub fn game_init(&mut self, scene: &mut SceneState) {
        self.phys.game_init(scene);
        self.phys.coll.flags = DYNCOLLF_DROPPED;
        if self.phys.coll.handle != 0 {
            scene.dyn_update(&self.phys.coll);
        }
        if self.item.id > GAMEITEM_NONE {
            if let Some(fid) = self.phys.base.frame_id {
                let mut pos = match scene.frame(fid) {
                    Some(f) => f.world_pos(),
                    None => Vec3::zero(),
                };
                pos.y += 0.4;
                let handle = if self.using_object.handle == 0 {
                    scene.alloc_handle()
                } else {
                    self.using_object.handle
                };
                let mut item = self.item;
                item.has_using_object = true;
                self.using_object = UsingObject {
                    handle,
                    pos,
                    radius_sq: 0.5,
                    flags: 0,
                    frame_id: Some(fid),
                    actor_id: Some(self.phys.base.actor_id),
                    sector_id: None,
                    item,
                };
                scene.add_using_object(self.using_object);
            }
        }
    }

    /// Port of `C_drop_in_weapon::GameDone` (Game.exe RVA `0x43950`).
    /// Preserves the dropped placement in `saved_*` before base `GameDone`,
    /// and unlinks/releases the frame if an active weapon item still owns it.
    pub fn game_done(&mut self, scene: &mut SceneState) {
        if let Some(fid) = self.phys.base.frame_id {
            if let Some(f) = scene.frame(fid) {
                self.phys.base.saved_pos = f.pos;
                self.phys.base.saved_rot = f.rot;
                self.phys.base.saved_parent = f.parent;
            }
        }
        self.phys.game_done(scene);
        if self.item.id > GAMEITEM_NONE && self.phys.base.act_state == ACTSTATE_ACTIVE {
            if let Some(fid) = self.phys.base.frame_id {
                scene.link_frame(fid, None);
                scene.release_frame(fid);
            }
        }
    }
}

// ---------------------------------------------------------------------------
// 4. C_grenade (5 functions: 0x45260, 0x452b0, 0x45620, 0x45290, 0x1b9b60)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
pub struct Grenade {
    pub bottle: BottleBase,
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

impl Default for Grenade {
    fn default() -> Self {
        Self::new()
    }
}

impl Grenade {
    /// Port of `C_grenade::C_grenade` (Game.exe RVA `0x45260`).
    pub fn new() -> Self {
        let mut bottle = BottleBase::new(ACTOR_GRENADE);
        bottle.base.unknown_6d = true;
        Self {
            bottle,
            timer: false,
            fuse_time: 0,
            impact: false,
            explode: false,
            explosion_radius: 0.0,
            explosion_power: 0.0,
            fire: false,
            fire_time: 0,
            fire_range: 0.0,
            fire_damage: 0.0,
            unknown_15c: true,
        }
    }

    /// Port of `C_grenade::~C_grenade` (Game.exe RVA `0x452b0`).
    pub fn destroy(&mut self, scene: &mut SceneState) {
        self.bottle.base.destroy(scene);
    }

    /// Port of `C_grenade::scalar deleting destructor` (Game.exe RVA `0x45290`).
    pub fn scalar_deleting_destructor(&mut self, scene: &mut SceneState, flags: u32) -> bool {
        self.destroy(scene);
        (flags & 1) != 0
    }

    /// Port of `C_grenade::GameInit` (Game.exe RVA `0x45620`).
    /// Runs `C_bottle::GameInit` and disables `set_states`, `impact`, `timer`, `explode`, `fire`.
    pub fn game_init(&mut self, scene: &mut SceneState) {
        self.bottle.game_init(scene);
        self.bottle.set_states = false;
        self.impact = false;
        self.timer = false;
        self.explode = false;
        self.fire = false;
    }

    /// Port of `C_grenade::SetFire` (Game.exe RVA `0x1b9b60`).
    pub fn set_fire(&mut self, on: bool, time: i32, range: f32, damage: f32) {
        self.fire = on;
        self.fire_time = time;
        self.fire_range = if range.is_finite() { range } else { 0.0 };
        self.fire_damage = if damage.is_finite() { damage } else { 0.0 };
    }
}

// ---------------------------------------------------------------------------
// 5. C_irenka (5 functions: 0x45850, 0x458a0, 0x45bb0, 0x45be0, 0x45da0)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
pub struct Irenka {
    pub base: ActorBase,
    pub road_block: bool,
    pub coll: DynCollObject,
    pub inv_matrix: Mat4,
    pub line_start: Vec2,
    pub line_end: Vec2,
}

impl Default for Irenka {
    fn default() -> Self {
        Self::new()
    }
}

impl Irenka {
    /// Port of `C_irenka::C_irenka` (Game.exe RVA `0x45850`).
    pub fn new() -> Self {
        Self {
            base: ActorBase::new(ACTOR_IRENKA),
            road_block: false,
            coll: DynCollObject::default(),
            inv_matrix: Mat4::identity(),
            line_start: Vec2::default(),
            line_end: Vec2::default(),
        }
    }

    /// Port of `C_irenka::~C_irenka` (Game.exe RVA `0x458a0`).
    pub fn destroy(&mut self, scene: &mut SceneState) {
        self.base.destroy(scene);
    }

    /// Port of `C_irenka::Deactivate` (Game.exe RVA `0x45bb0`).
    /// Unlinks and hides the spike strip frame, and erases its dynamic collision.
    pub fn deactivate(&mut self, scene: &mut SceneState) {
        if let Some(fid) = self.base.frame_id {
            scene.link_frame(fid, None);
            if let Some(f) = scene.frame_mut(fid) {
                f.on = false;
            }
        }
        if self.coll.handle != 0 {
            scene.dyn_erase(self.coll.handle);
        }
    }

    /// Port of `C_irenka::Activate` (Game.exe RVA `0x45be0`).
    /// Places the spike strip in its sector, enables its frame, computes its world XZ line,
    /// refreshes its inverse collision matrix and sphere position, and inserts its collision.
    pub fn activate(&mut self, scene: &mut SceneState) {
        let Some(fid) = self.base.frame_id else {
            return;
        };
        scene.set_frame_sector(fid);
        if let Some(f) = scene.frame_mut(fid) {
            f.on = true;
        }
        let Some((bvol, world_matrix)) = scene.frame(fid).map(|f| (f.hr_bvolume, f.world_matrix))
        else {
            return;
        };
        let start = Vec3::new(0.0, 0.0, bvol.bbox.min.z).transform_matrix(&world_matrix);
        let end = Vec3::new(0.0, 0.0, bvol.bbox.max.z).transform_matrix(&world_matrix);
        self.line_start = Vec2::new(start.x, start.z);
        self.line_end = Vec2::new(end.x, end.z);

        self.inv_matrix = world_matrix;
        self.inv_matrix.invert();

        let mut sphere_pos = bvol.bsphere.pos;
        sphere_pos.y += 0.5;
        sphere_pos = sphere_pos.transform_matrix(&world_matrix);

        if self.coll.handle == 0 {
            self.coll.handle = scene.alloc_handle();
        }
        self.coll.coll_type = DYNCOLL_OBB;
        self.coll.flags = DYNCOLLF_BOX;
        self.coll.frame_id = Some(fid);
        self.coll.owner_id = Some(self.base.actor_id);
        self.coll.matrix = world_matrix;
        self.coll.inv_matrix = self.inv_matrix;
        self.coll.bsphere.pos = sphere_pos;
        scene.dyn_insert(self.coll);
    }

    /// Port of `C_irenka::ZapichameSi` (Game.exe RVA `0x45da0`).
    /// Tests whether a tyre segment `from -> to` in XZ crosses the spike strip line.
    /// Short moves (`len^2 < 0.01`) are extended to length `0.1`.
    /// Preserves the PC Game.exe truncated-axis selection while guarding division by zero.
    pub fn zapichame_si(&self, from: &Vec3, to: &Vec3) -> bool {
        if !from.is_finite()
            || !to.is_finite()
            || !self.line_start.is_finite()
            || !self.line_end.is_finite()
        {
            return false;
        }
        let p = Vec2::new(from.x, from.z);
        let q_end = Vec2::new(to.x, to.z);
        let mut d = q_end.sub_vec(p);
        if d.square() < 0.01 {
            d.normalize();
            d = d.scale(0.1);
        }
        let e = self.line_end.sub_vec(self.line_start);
        let Some(hit) = Vec2::intersection(self.line_start, e, p, d) else {
            return false;
        };

        let r_strip = hit.sub_vec(self.line_start);
        let abs_ex = e.x.trunc().abs();
        let abs_ey = e.y.trunc().abs();
        let t_strip = if abs_ex > abs_ey && e.x != 0.0 {
            r_strip.x / e.x
        } else if e.y != 0.0 {
            r_strip.y / e.y
        } else if e.x != 0.0 {
            r_strip.x / e.x
        } else {
            return false;
        };
        if !t_strip.is_finite() || !(0.0..=1.0).contains(&t_strip) {
            return false;
        }

        let r_move = hit.sub_vec(p);
        let abs_dx = d.x.trunc().abs();
        let abs_dy = d.y.trunc().abs();
        let t_move = if abs_dx > abs_dy && d.x != 0.0 {
            r_move.x / d.x
        } else if d.y != 0.0 {
            r_move.y / d.y
        } else if d.x != 0.0 {
            r_move.x / d.x
        } else {
            return false;
        };
        t_move.is_finite() && (0.0..=1.0).contains(&t_move)
    }
}

// ---------------------------------------------------------------------------
// 6. C_smoke_trail (3 functions: 0xaa2b0, 0xaa300, 0xaa2e0)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
pub struct SmokeTrail {
    pub bottle: BottleBase,
}

impl Default for SmokeTrail {
    fn default() -> Self {
        Self::new()
    }
}

impl SmokeTrail {
    /// Port of `C_smoke_trail::C_smoke_trail` (Game.exe RVA `0xaa2b0`).
    pub fn new() -> Self {
        let mut bottle = BottleBase::new(ACTOR_SMOKE_TRAIL);
        bottle.use_coll = false;
        bottle.base.unknown_6d = false;
        Self { bottle }
    }

    /// Port of `C_smoke_trail::~C_smoke_trail` (Game.exe RVA `0xaa300`).
    pub fn destroy(&mut self, scene: &mut SceneState) {
        self.bottle.base.destroy(scene);
    }

    /// Port of `C_smoke_trail::scalar deleting destructor` (Game.exe RVA `0xaa2e0`).
    pub fn scalar_deleting_destructor(&mut self, scene: &mut SceneState, flags: u32) -> bool {
        self.destroy(scene);
        (flags & 1) != 0
    }
}

// ---------------------------------------------------------------------------
// 7. C_clock (1 function: 0x16ae10)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
pub struct Clock {
    pub base: ActorBase,
    pub hand_hour: Option<usize>,
    pub hand_minute: Option<usize>,
    pub hand_second: Option<usize>,
    pub elapsed: u32,
    pub angle_hour: f32,
    pub angle_minute: f32,
}

impl Default for Clock {
    fn default() -> Self {
        Self::new()
    }
}

impl Clock {
    pub fn new() -> Self {
        Self {
            base: ActorBase::new(ACTOR_CLOCK),
            hand_hour: None,
            hand_minute: None,
            hand_second: None,
            elapsed: 0,
            angle_hour: 0.0,
            angle_minute: 0.0,
        }
    }

    /// Port of `C_clock::~C_clock` (Game.exe RVA `0x16ae10`).
    pub fn destroy(&mut self, scene: &mut SceneState) {
        self.hand_hour = None;
        self.hand_minute = None;
        self.hand_second = None;
        self.base.destroy(scene);
    }
}

// ---------------------------------------------------------------------------
// 8. C_actor_shot (1 function: 0x166f80)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
pub struct ActorShot {
    pub base: ActorBase,
    pub sound: Option<usize>,
    pub weapon: i32,
    pub shot_time: i32,
    pub firing: bool,
    pub muzzle: i32,
    pub shoots: bool,
    pub particle: i32,
}

impl Default for ActorShot {
    fn default() -> Self {
        Self::new()
    }
}

impl ActorShot {
    pub fn new() -> Self {
        Self {
            base: ActorBase::new(ACTOR_ACTOR_SHOT),
            sound: None,
            weapon: -1,
            shot_time: -1,
            firing: false,
            muzzle: -1,
            shoots: false,
            particle: -1,
        }
    }

    /// Port of `C_actor_shot::~C_actor_shot` (Game.exe RVA `0x166f80`).
    pub fn destroy(&mut self, scene: &mut SceneState) {
        self.sound = None;
        self.firing = false;
        self.base.destroy(scene);
    }
}

// ---------------------------------------------------------------------------
// 9. C_animations_machine_de_luxe & S_track (4 functions: 0xe010, 0xe470, 0x116d0, 0x1c2520)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
pub struct AnimTrack {
    pub name: TrackName32,
    pub length: i32,
    pub key_time: i32,
    pub start_pos: Vec3,
    pub end_pos: Vec3,
    pub has_directions: bool,
    pub positions: Vec<Vec3>,
    pub directions: Vec<Vec3>,
}

impl Default for AnimTrack {
    fn default() -> Self {
        Self::new()
    }
}

impl AnimTrack {
    pub fn new() -> Self {
        Self {
            name: [0u8; 32],
            length: 0,
            key_time: 0,
            start_pos: Vec3::zero(),
            end_pos: Vec3::zero(),
            has_directions: false,
            positions: Vec::new(),
            directions: Vec::new(),
        }
    }

    pub fn set_name(&mut self, s: &str) {
        self.name = [0u8; 32];
        let bytes = s.as_bytes();
        let n = bytes.len().min(31);
        self.name[..n].copy_from_slice(&bytes[..n]);
    }

    /// Port of `C_animations_machine_de_luxe::S_track::~S_track` (Game.exe RVA `0xe470`).
    /// Releases `directions` and `positions` key buffers and resets track state.
    pub fn destroy(&mut self) {
        self.directions.clear();
        self.directions.shrink_to_fit();
        self.positions.clear();
        self.positions.shrink_to_fit();
        self.has_directions = false;
        self.length = 0;
        self.key_time = 0;
        self.name = [0u8; 32];
    }

    /// Port of `C_animations_machine_de_luxe::S_track::operator=` (Game.exe RVA `0x116d0`).
    /// Atomically stages bounded copies of `positions` and `directions` via `try_reserve_exact`
    /// before committing all fields so allocation or cap failures leave `self` unchanged.
    pub fn assign_from(&mut self, other: &Self) -> Result<(), &'static str> {
        if other.positions.len() > MAX_TRACK_KEYS || other.directions.len() > MAX_TRACK_KEYS {
            return Err("track key count exceeds MAX_TRACK_KEYS");
        }
        if !other.start_pos.is_finite() || !other.end_pos.is_finite() {
            return Err("non-finite track endpoint");
        }
        let mut staged_positions = Vec::new();
        staged_positions
            .try_reserve_exact(other.positions.len())
            .map_err(|_| "failed to reserve track positions")?;
        staged_positions.extend_from_slice(&other.positions);

        let mut staged_directions = Vec::new();
        staged_directions
            .try_reserve_exact(other.directions.len())
            .map_err(|_| "failed to reserve track directions")?;
        staged_directions.extend_from_slice(&other.directions);

        self.name = other.name;
        self.length = other.length;
        self.key_time = other.key_time;
        self.start_pos = other.start_pos;
        self.end_pos = other.end_pos;
        self.has_directions = other.has_directions;
        self.positions = staged_positions;
        self.directions = staged_directions;
        Ok(())
    }

    /// Port of `C_animations_machine_de_luxe::S_track::scalar deleting destructor`
    /// (Game.exe RVA `0x1c2520`).
    pub fn scalar_deleting_destructor(&mut self, flags: u32) -> bool {
        self.destroy();
        (flags & 1) != 0
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct AnimationsMachineDeLuxe {
    pub actor_id: Option<u64>,
    pub element_id: Option<u64>,
    pub model_id: Option<usize>,
    pub anim0_on: bool,
    pub anim0_stop_blended: bool,
    pub anim0_once: bool,
    pub anim1_on: bool,
    pub anim1_stop_blended: bool,
    pub anim1_once: bool,
    pub stage_blending: bool,
    pub blend: f32,
    pub blend_speed: f32,
    pub anim_index: u32,
    pub next_start: f32,
    pub anim0_id: u32,
    pub anim1_id: u32,
    pub track: i32,
    pub track_pos: Vec3,
    pub track_time: u32,
    pub track_matrix: Mat4,
    pub prev_track: i32,
    pub prev_blend: f32,
    pub prev_blend_speed: f32,
    pub prev_track_time: u32,
    pub prev_track_pos: Vec3,
    pub prev_track_matrix: Mat4,
    pub correcting: bool,
    pub correction_speed: f32,
    pub correction: f32,
    pub correction_offset: Vec3,
    pub ext_on: bool,
    pub ext_fading: bool,
    pub ext_blend: f32,
    pub ext_target: f32,
    pub ext_speed: f32,
    pub ext_once: bool,
    pub ext_end: i32,
    pub ext_blocking: bool,
    pub ext_id: u16,
    pub disabled: bool,
    pub track_offset: Vec3,
    pub land_height: f32,
    pub land_reverse: bool,
    pub land_slot: u8,
}

impl Default for AnimationsMachineDeLuxe {
    fn default() -> Self {
        Self::new()
    }
}

impl AnimationsMachineDeLuxe {
    /// Port of `C_animations_machine_de_luxe::C_animations_machine_de_luxe`
    /// (Game.exe RVA `0xe010`).
    /// Clears `actor` and `model` pointers (and deterministic zero/sentinel state).
    pub fn new() -> Self {
        Self {
            actor_id: None,
            element_id: None,
            model_id: None,
            anim0_on: false,
            anim0_stop_blended: false,
            anim0_once: false,
            anim1_on: false,
            anim1_stop_blended: false,
            anim1_once: false,
            stage_blending: false,
            blend: 0.0,
            blend_speed: 0.0,
            anim_index: 0,
            next_start: -1.0,
            anim0_id: u32::MAX,
            anim1_id: u32::MAX,
            track: -1,
            track_pos: Vec3::zero(),
            track_time: 0,
            track_matrix: Mat4::identity(),
            prev_track: -1,
            prev_blend: 0.0,
            prev_blend_speed: 0.0,
            prev_track_time: 0,
            prev_track_pos: Vec3::zero(),
            prev_track_matrix: Mat4::identity(),
            correcting: false,
            correction_speed: 0.0,
            correction: 0.0,
            correction_offset: Vec3::zero(),
            ext_on: false,
            ext_fading: false,
            ext_blend: 0.0,
            ext_target: 0.0,
            ext_speed: 0.0,
            ext_once: false,
            ext_end: 0,
            ext_blocking: false,
            ext_id: 0xffff,
            disabled: false,
            track_offset: Vec3::zero(),
            land_height: 0.0,
            land_reverse: false,
            land_slot: 0,
        }
    }
}

// ---------------------------------------------------------------------------
// 10. C_bridge (4 functions: 0x167d10, 0x167e20, 0x16a840, 0x167e00)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct BridgeCol {
    pub vol_id: u64,
    pub matrix: Mat4,
    pub inv_matrix: Mat4,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SteamshipParnik {
    pub route: i32,
    pub node: i32,
    pub last_node: i32,
    pub pos: f32,
    pub model: Option<usize>,
    pub speed: f32,
    pub leonardo: Option<usize>,
    pub kate: Option<usize>,
    pub sound: Option<usize>,
}

impl Default for SteamshipParnik {
    fn default() -> Self {
        Self {
            route: PARNIK_NO_ROUTE,
            node: 0,
            last_node: 0,
            pos: 0.0,
            model: None,
            speed: 0.0,
            leonardo: None,
            kate: None,
            sound: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct BridgeGlobals {
    pub parnik: [SteamshipParnik; PARNIKS],
    pub global_first_bridge: bool,
}

impl Default for BridgeGlobals {
    fn default() -> Self {
        Self {
            parnik: [SteamshipParnik::default(); PARNIKS],
            global_first_bridge: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Bridge {
    pub base: ActorBase,
    pub colls: Vec<BridgeCol>,
    pub other_colls: Vec<BridgeCol>,
    pub other_frame: Option<usize>,
    pub sound: Option<usize>,
    pub signal_sound: Option<usize>,
    pub lights: [Option<usize>; 6],
    pub nadparnik_coll: Option<u64>,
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

impl Default for Bridge {
    fn default() -> Self {
        Self::new()
    }
}

impl Bridge {
    /// Port of `C_bridge::C_bridge` (Game.exe RVA `0x167d10`).
    /// Leaves open to 50 degrees in 30 s, close in 20 s, down time 120 s, signal 4 s,
    /// up time 10 s, phase 7, sound table IDs initialized.
    pub fn new() -> Self {
        Self {
            base: ActorBase::new(ACTOR_BRIDGE),
            colls: Vec::new(),
            other_colls: Vec::new(),
            other_frame: None,
            sound: None,
            signal_sound: None,
            lights: [None; 6],
            nadparnik_coll: None,
            nadparnik_matrix: Mat4::identity(),
            nadparnik_inv_matrix: Mat4::identity(),
            phase: 7,
            shut: false,
            index: 0,
            state: 0,
            angle: 0.0,
            last_angle: -1.0,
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

    /// Port of `C_bridge::~C_bridge` (Game.exe RVA `0x167e20`).
    /// Resets `globalFirstBridge = true`, clears leaf collision lists, and destroys base actor.
    pub fn destroy(&mut self, scene: &mut SceneState, globals: &mut BridgeGlobals) {
        globals.global_first_bridge = true;
        self.other_colls.clear();
        self.colls.clear();
        self.base.destroy(scene);
    }

    /// Port of `C_bridge::scalar deleting destructor` (Game.exe RVA `0x167e00`).
    pub fn scalar_deleting_destructor(
        &mut self,
        scene: &mut SceneState,
        globals: &mut BridgeGlobals,
        flags: u32,
    ) -> bool {
        self.destroy(scene, globals);
        (flags & 1) != 0
    }

    /// Port of `C_bridge::SetTitanic` (Game.exe RVA `0x16a840`).
    /// For bridge index != 0 (the steamship-managing bridge), places or removes
    /// Leonardo (`Tommy.i3d` at `(0.0, 4.7, 37.0)`) and Kate (`czena06.i3d` at
    /// `(0.0, 4.7, 37.4)`) on each steamship's bow.
    pub fn set_titanic(&self, scene: &mut SceneState, globals: &mut BridgeGlobals, on: bool) {
        if self.index == 0 {
            return;
        }
        let forward_rot = Quat::from_dir(Vec3::new(0.0, 0.0, 1.0), 0.0);
        for p in &mut globals.parnik {
            if on {
                if p.leonardo.is_none() {
                    let leo = scene.create_frame("Leonardo", FrameType::Model);
                    scene.open_model(leo, "Tommy.i3d");
                    if let Some(f) = scene.frame_mut(leo) {
                        f.on = true;
                        f.parent = p.model;
                        f.pos = Vec3::new(0.0, 4.7, 37.0);
                        f.rot = forward_rot;
                    }
                    scene.update_frame(leo);
                    p.leonardo = Some(leo);
                }
                if p.kate.is_none() {
                    let kate = scene.create_frame("Kate", FrameType::Model);
                    scene.open_model(kate, "czena06.i3d");
                    if let Some(f) = scene.frame_mut(kate) {
                        f.on = true;
                        f.parent = p.model;
                        f.pos = Vec3::new(0.0, 4.7, 37.4);
                        f.rot = forward_rot;
                    }
                    scene.update_frame(kate);
                    p.kate = Some(kate);
                }
            } else {
                if let Some(leo) = p.leonardo.take() {
                    scene.release_frame(leo);
                }
                if let Some(kate) = p.kate.take() {
                    scene.release_frame(kate);
                }
            }
        }
    }
}

// ---------------------------------------------------------------------------
// 11. C_web_node (1 function: 0x38ee0)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
pub struct WebNode {
    pub pos: Vec3,
    pub flags: u16,
    pub id: u16,
    pub width: u32,
    pub packed_desc: u32,
    pub max_conns: u8,
    pub num_conns: u8,
}

impl Default for WebNode {
    fn default() -> Self {
        Self {
            pos: Vec3::zero(),
            flags: 0,
            id: 0,
            width: 50,
            packed_desc: 0,
            max_conns: 0,
            num_conns: 0,
        }
    }
}

impl WebNode {
    /// Port of `C_web_node::GetPos` (Game.exe RVA `0x38ee0`).
    pub fn get_pos(&self) -> Vec3 {
        Vec3::new(self.pos.x, self.pos.y, self.pos.z)
    }
}

// ---------------------------------------------------------------------------
// 12. C_human inline state helpers (3 functions: 0x11af40, 0x11af60, 0x11af70)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Default)]
pub struct HumanState {
    pub throw_dir: Vec3,
    pub anim_set: i32,
}

impl HumanState {
    /// Port of `C_human::SetThrowDir` (Game.exe RVA `0x11af40`).
    pub fn set_throw_dir(&mut self, dir: Vec3) {
        if dir.is_finite() {
            self.throw_dir = dir;
        }
    }

    /// Port of `C_human::ClearAnimSet` (Game.exe RVA `0x11af60`).
    pub fn clear_anim_set(&mut self) {
        self.anim_set = 0;
    }

    /// Port of `C_human::SetAnimSetPanic` (Game.exe RVA `0x11af70`).
    pub fn set_anim_set_panic(&mut self) {
        self.anim_set = HUMAN_ANIMSET_PANIC;
    }
}

// ---------------------------------------------------------------------------
// Unit Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    fn approx(a: f32, b: f32, eps: f32) -> bool {
        (a - b).abs() <= eps
    }

    #[test]
    fn detector_dummy_count_and_erase_and_create_uo() {
        let mut scene = SceneState::new();
        let sector_id = scene.create_frame("sec_main", FrameType::Sector);
        let group_id = scene.create_frame("group", FrameType::Null);
        scene.link_frame(group_id, Some(sector_id));
        let det_frame = scene.create_frame("det_01", FrameType::Dummy);
        scene.link_frame(det_frame, Some(group_id));
        scene.frame_mut(det_frame).unwrap().pos = Vec3::new(3.0, 4.0, 5.0);
        scene.update_frame(det_frame);

        let mut det = Detector::new();
        det.base.actor_id = 42;
        det.base.frame_id = Some(det_frame);

        // cbDummyCount tests: DYNB prefix, short string, non-matching prefix, None detector
        let mut d1 = FrameNode::new(100, "d1", FrameType::Dummy);
        d1.property = "DYNB_box1".to_string();
        let mut d2 = FrameNode::new(101, "d2", FrameType::Dummy);
        d2.property = "DYN".to_string();
        let mut d3 = FrameNode::new(102, "d3", FrameType::Dummy);
        d3.property = "STATIC".to_string();
        let mut d4 = FrameNode::new(103, "d4", FrameType::Dummy);
        d4.property = "DYNB".to_string();

        assert_eq!(Detector::cb_dummy_count(&d1, None), EnumRet::Ok);
        assert_eq!(Detector::cb_dummy_count(&d1, Some(&mut det)), EnumRet::Ok);
        assert_eq!(Detector::cb_dummy_count(&d2, Some(&mut det)), EnumRet::Ok);
        assert_eq!(Detector::cb_dummy_count(&d3, Some(&mut det)), EnumRet::Ok);
        assert_eq!(Detector::cb_dummy_count(&d4, Some(&mut det)), EnumRet::Ok);
        assert_eq!(det.num_colls, 2);

        // EraseColls: insert 2 dynamic colls, verify reverse erase order and array clearing
        let h1 = scene.alloc_handle();
        let h2 = scene.alloc_handle();
        scene.dyn_insert(DynCollObject {
            handle: h1,
            ..Default::default()
        });
        scene.dyn_insert(DynCollObject {
            handle: h2,
            ..Default::default()
        });
        det.colls = vec![h1, h2];
        det.coll_matrices = vec![Mat4::identity(); 2];
        det.coll_inv_matrices = vec![Mat4::identity(); 2];
        det.erase_colls(&mut scene);
        assert_eq!(det.num_colls, 0);
        assert!(det.colls.is_empty());
        assert!(det.coll_matrices.is_empty());
        assert!(det.coll_inv_matrices.is_empty());
        assert!(!scene.has_dyn_coll(h1));
        assert!(!scene.has_dyn_coll(h2));
        assert_eq!(scene.dyn_erase_log, vec![h2, h1]);

        // CreateUO with in_sector = true resolves sector ancestor
        det.create_uo(&mut scene, 2002, true);
        assert!(det.wait_for_use);
        assert_eq!(det.base.act_state, ACTSTATE_INACTIVE);
        assert_eq!(det.using_object.pos, Vec3::new(3.0, 4.0, 5.0));
        assert!(approx(det.using_object.radius_sq, 1.5, 1e-6));
        assert_eq!(det.using_object.item.id, GAMEITEM_SPECIAL_ACTION);
        assert_eq!(det.using_object.item.ammo_loaded, 2002);
        assert_eq!(det.using_object.sector_id, Some(sector_id));
        assert!(scene.has_using_object(det.using_object.handle));

        // CreateUO with in_sector = false leaves sector None
        det.create_uo(&mut scene, 2003, false);
        assert_eq!(det.using_object.sector_id, None);
        assert_eq!(det.using_object.item.ammo_loaded, 2003);
    }

    #[test]
    fn detector_create_uo_cyclic_parent_terminates() {
        let mut scene = SceneState::new();
        let a = scene.create_frame("a", FrameType::Null);
        let b = scene.create_frame("b", FrameType::Null);
        scene.link_frame(a, Some(b));
        scene.link_frame(b, Some(a));
        let mut det = Detector::new();
        det.base.frame_id = Some(a);
        det.create_uo(&mut scene, 10, true);
        assert_eq!(det.using_object.sector_id, None);
        assert!(det.wait_for_use);
    }

    #[test]
    fn door_lifecycle_open_angle_using_object_and_dtor() {
        let mut scene = SceneState::new();
        scene.global_actor_refs = 1;
        let fid = scene.create_frame("door_01", FrameType::Model);
        {
            let f = scene.frame_mut(fid).unwrap();
            f.pos = Vec3::new(1.0, 0.0, 2.0);
            f.hr_bvolume.bsphere = BSphere {
                pos: Vec3::new(0.5, 1.0, 0.0),
                radius: 1.2,
            };
        }
        scene.update_frame(fid);

        let mut door = Door::new();
        assert_eq!(door.base.actor_type, ACTOR_DOOR);
        assert!(door.open_away);
        assert!(!door.reverse);
        assert!(approx(door.max_angle, PI / 2.0, 1e-6));
        assert!(approx(door.open_speed, 0.004, 1e-6));
        assert!(approx(door.close_speed, 0.004, 1e-6));
        assert_eq!(read_cstr_bytes(&door.open_sound), "d_woodop.wav");
        assert_eq!(read_cstr_bytes(&door.close_sound), "d_woodcl.wav");
        assert_eq!(read_cstr_bytes(&door.lock_sound), "d_woodlo.wav");
        assert_eq!(door.get_state(), DoorState::Closed);

        door.base.frame_id = Some(fid);
        door.base.game_init(&mut scene);
        door.coll.handle = scene.alloc_handle();
        scene.dyn_insert(door.coll);

        // Enable / disable using object
        door.enable_using_object(&mut scene, true);
        assert_ne!(door.door_flags & DOORF_USING, 0);
        assert!(scene.has_using_object(door.using_object.handle));
        door.enable_using_object(&mut scene, false);
        assert_eq!(door.door_flags & DOORF_USING, 0);
        assert!(!scene.has_using_object(door.using_object.handle));
        door.enable_using_object(&mut scene, true);

        // SetOpenAngle turns frame and updates collision
        door.set_open_angle(&mut scene, 0.5);
        assert_eq!(door.get_state(), DoorState::Open);
        assert!(approx(door.angle, PI / 4.0, 1e-6));
        assert!(scene.dyn_update_log.contains(&door.coll.handle));
        let frame_rot = scene.frame(fid).unwrap().rot;
        assert!(approx(frame_rot.s, (PI / 8.0).cos(), 1e-5));

        // Non-finite open angle is safely ignored
        door.set_open_angle(&mut scene, f32::NAN);
        assert!(approx(door.angle, PI / 4.0, 1e-6));

        // GameDone restores locked & reverse from door_flags and cleans coll/UO
        door.door_flags |= DOORF_LOCKED | DOORF_REVERSE;
        door.locked = false;
        door.reverse = false;
        door.game_done(&mut scene);
        assert!(door.locked);
        assert!(door.reverse);
        assert!(!scene.has_dyn_coll(door.coll.handle));
        assert!(!scene.has_using_object(door.using_object.handle));

        // DOORF_NO_USE prevents enabling UO
        door.door_flags |= DOORF_NO_USE;
        door.door_flags &= !DOORF_USING;
        door.enable_using_object(&mut scene, true);
        assert_eq!(door.door_flags & DOORF_USING, 0);

        // scalar deleting destructor
        assert!(!door.scalar_deleting_destructor(&mut scene, 0));
        assert!(door.base.destroyed);
        assert_eq!(scene.global_actor_refs, 0);
        assert!(door.scalar_deleting_destructor(&mut scene, 1));
    }

    #[test]
    fn drop_in_weapon_init_done_and_dtor() {
        let mut scene = SceneState::new();
        scene.global_actor_refs = 1;
        let primary = scene.create_frame("primary", FrameType::Sector);
        scene.primary_sector = Some(primary);
        let fid = scene.create_frame("colt_model", FrameType::Model);
        {
            let f = scene.frame_mut(fid).unwrap();
            f.pos = Vec3::new(10.0, 2.0, -4.0);
            f.hr_bvolume.bbox = BBox {
                min: Vec3::new(-0.2, -0.1, -0.3),
                max: Vec3::new(0.2, 0.1, 0.3),
            };
        }
        scene.update_frame(fid);

        let mut w = DropInWeapon::new();
        assert_eq!(w.phys.base.actor_type, ACTOR_DROP_IN_WEAPON);
        assert!(approx(w.phys.gravity, 10.0, 1e-6));
        assert!(approx(w.phys.max_step, 0.028, 1e-6));
        w.phys.base.actor_id = 77;
        w.phys.base.frame_id = Some(fid);
        w.item = GameItem {
            id: 5,
            ammo_loaded: 6,
            ammo_hidden: 18,
            has_using_object: false,
        };
        w.phys.velocity = Vec3::new(1.0, 0.0, 0.0);

        w.game_init(&mut scene);
        assert_eq!(w.phys.coll.flags, DYNCOLLF_DROPPED);
        assert!(scene.has_dyn_coll(w.phys.coll.handle));
        assert!(scene.has_using_object(w.using_object.handle));
        assert!(approx(w.using_object.pos.y, 2.4, 1e-6));
        assert!(approx(w.using_object.radius_sq, 0.5, 1e-6));
        assert_eq!(w.phys.base.act_state, ACTSTATE_ACTIVE);

        // Move frame before GameDone; active weapon frame should be unlinked & released
        scene.frame_mut(fid).unwrap().pos = Vec3::new(12.0, 1.0, -3.0);
        w.game_done(&mut scene);
        assert_eq!(w.phys.base.saved_pos, Vec3::new(12.0, 1.0, -3.0));
        assert!(!scene.has_dyn_coll(w.phys.coll.handle));
        assert!(scene.frame(fid).unwrap().released);
        assert_eq!(scene.frame(fid).unwrap().parent, None);

        assert!(w.scalar_deleting_destructor(&mut scene, 1));
        assert!(w.phys.base.destroyed);
        assert_eq!(scene.global_actor_refs, 0);
    }

    #[test]
    fn grenade_ctor_game_init_set_fire_and_dtors() {
        let mut scene = SceneState::new();
        scene.global_actor_refs = 1;
        let fid = scene.create_frame("grenade_01", FrameType::Model);
        scene.frame_mut(fid).unwrap().hr_bvolume.bbox = BBox {
            min: Vec3::new(-0.1, -0.1, -0.1),
            max: Vec3::new(0.1, 0.1, 0.1),
        };
        scene.update_frame(fid);

        let mut g = Grenade::new();
        assert_eq!(g.bottle.base.actor_type, ACTOR_GRENADE);
        assert!(g.bottle.base.unknown_6d);
        assert!(g.unknown_15c);
        assert!(g.bottle.use_coll);

        g.bottle.base.frame_id = Some(fid);
        g.impact = true;
        g.timer = true;
        g.explode = true;
        g.fire = true;
        g.game_init(&mut scene);
        assert!(!g.bottle.set_states);
        assert!(!g.impact);
        assert!(!g.timer);
        assert!(!g.explode);
        assert!(!g.fire);
        assert_eq!(g.bottle.base.act_state, ACTSTATE_INACTIVE);
        assert!(scene.has_dyn_coll(g.bottle.coll.handle));

        g.set_fire(true, 5000, 2.5, 50.0);
        assert!(g.fire);
        assert_eq!(g.fire_time, 5000);
        assert!(approx(g.fire_range, 2.5, 1e-6));
        assert!(approx(g.fire_damage, 50.0, 1e-6));

        // Non-finite inputs sanitized
        g.set_fire(true, 1000, f32::INFINITY, f32::NAN);
        assert_eq!(g.fire_range, 0.0);
        assert_eq!(g.fire_damage, 0.0);

        assert!(!g.scalar_deleting_destructor(&mut scene, 0));
        assert!(g.bottle.base.destroyed);
        assert_eq!(scene.global_actor_refs, 0);
    }

    #[test]
    fn irenka_activate_deactivate_and_zapichame_si() {
        let mut scene = SceneState::new();
        scene.global_actor_refs = 1;
        let sec = scene.create_frame("sec", FrameType::Sector);
        scene.primary_sector = Some(sec);
        let fid = scene.create_frame("barrier", FrameType::Model);
        {
            let f = scene.frame_mut(fid).unwrap();
            f.pos = Vec3::new(0.0, 0.0, 0.0);
            f.hr_bvolume.bbox = BBox {
                min: Vec3::new(-0.05, 0.0, -3.0),
                max: Vec3::new(0.05, 1.0, 3.0),
            };
            f.hr_bvolume.bsphere = BSphere {
                pos: Vec3::zero(),
                radius: 3.1,
            };
        }
        scene.update_frame(fid);

        let mut ir = Irenka::new();
        assert_eq!(ir.base.actor_type, ACTOR_IRENKA);
        ir.base.frame_id = Some(fid);
        ir.activate(&mut scene);
        assert!(scene.frame(fid).unwrap().on);
        assert_eq!(scene.frame(fid).unwrap().sector_id, Some(sec));
        assert!(approx(ir.line_start.x, 0.0, 1e-6));
        assert!(approx(ir.line_start.y, -3.0, 1e-6));
        assert!(approx(ir.line_end.x, 0.0, 1e-6));
        assert!(approx(ir.line_end.y, 3.0, 1e-6));
        assert!(approx(ir.coll.bsphere.pos.y, 0.5, 1e-6));
        assert!(scene.has_dyn_coll(ir.coll.handle));

        // Crossing segment: (-2, 0, 0) -> (2, 0, 0) crosses strip at (0, 0)
        assert!(ir.zapichame_si(&Vec3::new(-2.0, 0.0, 0.0), &Vec3::new(2.0, 0.0, 0.0)));
        // Missing segment outside strip Z bounds
        assert!(!ir.zapichame_si(&Vec3::new(-2.0, 0.0, 5.0), &Vec3::new(2.0, 0.0, 5.0)));
        // Parallel segment along Z
        assert!(!ir.zapichame_si(&Vec3::new(1.0, 0.0, -2.0), &Vec3::new(1.0, 0.0, 2.0)));
        // Short move lengthened to 0.1 crossing strip
        assert!(ir.zapichame_si(&Vec3::new(-0.02, 0.0, 0.0), &Vec3::new(0.02, 0.0, 0.0)));
        // Non-finite input returns false
        assert!(!ir.zapichame_si(&Vec3::new(f32::NAN, 0.0, 0.0), &Vec3::new(1.0, 0.0, 0.0)));

        ir.deactivate(&mut scene);
        assert!(!scene.frame(fid).unwrap().on);
        assert_eq!(scene.frame(fid).unwrap().parent, None);
        assert!(!scene.has_dyn_coll(ir.coll.handle));

        ir.destroy(&mut scene);
        assert!(ir.base.destroyed);
        assert_eq!(scene.global_actor_refs, 0);
    }

    #[test]
    fn smoke_trail_clock_and_actor_shot_dtors() {
        let mut scene = SceneState::new();
        scene.global_actor_refs = 3;

        let mut st = SmokeTrail::new();
        assert_eq!(st.bottle.base.actor_type, ACTOR_SMOKE_TRAIL);
        assert!(!st.bottle.use_coll);
        assert!(!st.bottle.base.unknown_6d);
        assert!(st.scalar_deleting_destructor(&mut scene, 1));
        assert!(st.bottle.base.destroyed);

        let mut clk = Clock::new();
        assert_eq!(clk.base.actor_type, ACTOR_CLOCK);
        clk.hand_hour = Some(1);
        clk.destroy(&mut scene);
        assert!(clk.base.destroyed);
        assert_eq!(clk.hand_hour, None);

        let mut shot = ActorShot::new();
        assert_eq!(shot.base.actor_type, ACTOR_ACTOR_SHOT);
        shot.firing = true;
        shot.destroy(&mut scene);
        assert!(shot.base.destroyed);
        assert!(!shot.firing);
        assert_eq!(scene.global_actor_refs, 0);
    }

    #[test]
    fn animations_machine_and_track_ops() {
        let machine = AnimationsMachineDeLuxe::new();
        assert_eq!(machine.actor_id, None);
        assert_eq!(machine.model_id, None);
        assert_eq!(machine.track, -1);
        assert_eq!(machine.ext_id, 0xffff);

        let mut src = AnimTrack::new();
        src.set_name("walk.tck");
        src.length = 1200;
        src.key_time = 40;
        src.start_pos = Vec3::new(0.0, 0.0, 0.0);
        src.end_pos = Vec3::new(0.0, 0.0, 2.5);
        src.has_directions = true;
        src.positions = vec![Vec3::new(0.0, 0.0, 0.0), Vec3::new(0.0, 0.0, 2.5)];
        src.directions = vec![Vec3::new(0.0, 0.0, 1.0), Vec3::new(0.0, 0.0, 1.0)];

        let mut dst = AnimTrack::new();
        dst.assign_from(&src).unwrap();
        assert_eq!(read_cstr_bytes(&dst.name), "walk.tck");
        assert_eq!(dst.length, 1200);
        assert_eq!(dst.key_time, 40);
        assert_eq!(dst.positions.len(), 2);
        assert_eq!(dst.directions.len(), 2);
        assert!(dst.has_directions);

        // Non-finite track assignment rejected atomically without mutating dst
        let mut bad = src.clone();
        bad.end_pos.x = f32::NAN;
        assert!(dst.assign_from(&bad).is_err());
        assert_eq!(dst.length, 1200);

        // scalar deleting destructor destroys track buffers
        assert!(dst.scalar_deleting_destructor(1));
        assert!(dst.positions.is_empty());
        assert!(dst.directions.is_empty());
        assert!(!dst.has_directions);
        assert_eq!(dst.length, 0);
    }

    #[test]
    fn bridge_ctor_dtor_and_set_titanic() {
        let mut scene = SceneState::new();
        scene.global_actor_refs = 2;
        let mut globals = BridgeGlobals {
            global_first_bridge: false,
            ..Default::default()
        };
        let ship0 = scene.create_frame("most_parnik_0", FrameType::Model);
        let ship1 = scene.create_frame("most_parnik_1", FrameType::Model);
        globals.parnik[0].model = Some(ship0);
        globals.parnik[1].model = Some(ship1);

        let mut b0 = Bridge::new();
        assert_eq!(b0.base.actor_type, ACTOR_BRIDGE);
        assert_eq!(b0.down_time, 120_000);
        assert_eq!(b0.signal_time, 4_000);
        assert_eq!(b0.raise_time, 30_000);
        assert_eq!(b0.up_time, 10_000);
        assert_eq!(b0.lower_time, 20_000);
        assert_eq!(b0.phase, 7);
        assert_eq!(b0.sound_raise, SOUND_BRIDGE_RAISE);
        assert!(approx(b0.max_angle, 50.0 * PI / 180.0, 1e-6));

        // index == 0 does nothing in SetTitanic
        b0.index = 0;
        b0.set_titanic(&mut scene, &mut globals, true);
        assert_eq!(globals.parnik[0].leonardo, None);
        assert_eq!(globals.parnik[0].kate, None);

        // index == 1 spawns Leonardo and Kate on both steamships
        let mut b1 = Bridge::new();
        b1.index = 1;
        b1.set_titanic(&mut scene, &mut globals, true);
        for p in &globals.parnik {
            let leo_id = p.leonardo.expect("Leonardo created");
            let kate_id = p.kate.expect("Kate created");
            let leo = scene.frame(leo_id).unwrap();
            let kate = scene.frame(kate_id).unwrap();
            assert_eq!(leo.name, "Leonardo");
            assert_eq!(leo.model_asset.as_deref(), Some("Tommy.i3d"));
            assert_eq!(leo.parent, p.model);
            assert_eq!(leo.pos, Vec3::new(0.0, 4.7, 37.0));
            assert_eq!(kate.name, "Kate");
            assert_eq!(kate.model_asset.as_deref(), Some("czena06.i3d"));
            assert_eq!(kate.parent, p.model);
            assert_eq!(kate.pos, Vec3::new(0.0, 4.7, 37.4));
        }

        // Calling SetTitanic(true) again is idempotent (reuses existing handles)
        let saved_leo = globals.parnik[0].leonardo;
        b1.set_titanic(&mut scene, &mut globals, true);
        assert_eq!(globals.parnik[0].leonardo, saved_leo);

        // Turning off releases Leonardo and Kate and clears pointers
        b1.set_titanic(&mut scene, &mut globals, false);
        assert_eq!(globals.parnik[0].leonardo, None);
        assert_eq!(globals.parnik[0].kate, None);
        assert!(scene.frame(saved_leo.unwrap()).unwrap().released);

        // Bridge destructors restore global_first_bridge
        globals.global_first_bridge = false;
        assert!(!b0.scalar_deleting_destructor(&mut scene, &mut globals, 0));
        assert!(globals.global_first_bridge);
        assert!(b1.scalar_deleting_destructor(&mut scene, &mut globals, 1));
        assert_eq!(scene.global_actor_refs, 0);
    }

    #[test]
    fn web_node_vector_ops_and_human_state() {
        let node = WebNode {
            pos: Vec3::new(12.5, -3.25, 44.0),
            ..Default::default()
        };
        assert_eq!(node.get_pos(), Vec3::new(12.5, -3.25, 44.0));

        let a = Vec3::new(2.0, -3.0, 4.5);
        let b = Vec3::new(0.5, 4.0, -2.0);
        let prod = a.mul_componentwise(&b);
        assert!(prod.eq_components(&Vec3::new(1.0, -12.0, -9.0)));
        assert!(!a.eq_components(&b));
        assert!(!Vec3::new(f32::NAN, 0.0, 0.0).eq_components(&Vec3::new(f32::NAN, 0.0, 0.0)));

        let mut h = HumanState::default();
        h.set_throw_dir(Vec3::new(0.0, 0.5, 0.866));
        assert!(h.throw_dir.eq_components(&Vec3::new(0.0, 0.5, 0.866)));
        h.set_throw_dir(Vec3::new(f32::NAN, 1.0, 0.0));
        assert!(h.throw_dir.eq_components(&Vec3::new(0.0, 0.5, 0.866)));

        h.set_anim_set_panic();
        assert_eq!(h.anim_set, HUMAN_ANIMSET_PANIC);
        h.clear_anim_set();
        assert_eq!(h.anim_set, 0);
    }

    #[test]
    fn scene_state_default_handle_and_depth2_update_frame() {
        let mut s = SceneState::default();
        assert_eq!(s.alloc_handle(), 1);
        assert_eq!(s.alloc_handle(), 2);

        // Even if next_handle is manually zeroed, alloc_handle normalizes it to 1.
        s.next_handle = 0;
        assert_eq!(s.alloc_handle(), 1);
        assert_eq!(s.alloc_handle(), 2);

        // Depth-2 hierarchy must not double-apply grandparent transform.
        let gp = s.create_frame("grandparent", FrameType::Null);
        let p = s.create_frame("parent", FrameType::Null);
        let c = s.create_frame("child", FrameType::Null);
        s.frame_mut(gp).unwrap().pos = Vec3::new(10.0, 0.0, 0.0);
        s.frame_mut(p).unwrap().pos = Vec3::new(5.0, 0.0, 0.0);
        s.frame_mut(c).unwrap().pos = Vec3::new(2.0, 0.0, 0.0);
        s.link_frame(p, Some(gp));
        s.link_frame(c, Some(p));

        s.update_frame(gp);
        s.update_frame(p);
        s.update_frame(c);
        assert!(approx(s.frame(p).unwrap().world_pos().x, 15.0, 1e-5));
        assert!(approx(s.frame(c).unwrap().world_pos().x, 17.0, 1e-5));
    }

    #[test]
    fn irenka_small_horizontal_move_far_away_does_not_puncture_and_mat4_invert_finiteness() {
        let mut strip = Irenka::new();
        strip.line_start = Vec2::new(0.0, -5.0);
        strip.line_end = Vec2::new(0.0, 5.0);

        // Small horizontal move far away (x = 10 -> 10.5, z = 0): line intersects at x=0,
        // so t_move = -20.0, which must NOT puncture.
        assert!(!strip.zapichame_si(&Vec3::new(10.0, 0.0, 0.0), &Vec3::new(10.5, 0.0, 0.0)));
        // Small horizontal move actually crossing x=0 (x = -0.2 -> 0.3, z = 0) MUST puncture.
        assert!(strip.zapichame_si(&Vec3::new(-0.2, 0.0, 0.0), &Vec3::new(0.3, 0.0, 0.0)));

        // Mat4::invert rejects non-finite translation and overflowing outputs.
        let mut nan_t = Mat4::identity();
        nan_t.m[3][0] = f32::NAN;
        assert!(!nan_t.invert());
        assert_eq!(nan_t, Mat4::identity());

        let mut overflow_t = Mat4::identity();
        overflow_t.m[0][0] = 1e-3;
        overflow_t.m[3][0] = 1e37;
        assert!(!overflow_t.invert());
        assert_eq!(overflow_t, Mat4::identity());
    }
}
