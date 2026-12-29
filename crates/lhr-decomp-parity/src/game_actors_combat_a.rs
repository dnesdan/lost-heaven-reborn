#![forbid(unsafe_code)]
//! Remaining Game.exe Combat/Prop Actors Part A (Game.exe) - ported from mafia-re.
//!
//! Covers 43 functions across seven actor subsystems:
//! - `C_DropOut` (7 functions: ctor, dtor, GameInit, GameDone, ChangeState, InitWheel, InitBox)
//! - `C_blood` / `C_blood_manager` (8 functions: Tick, Init, ctor, dtor, GameInit, GameDone, Tick, AddBlood)
//! - `C_bottle` (10 functions: ctor, dtor, Init, AI, Update, GameInit, GameDone, SaveGameGetSize, AbsoluteImpulse, Hit)
//! - `C_box_new` (1 function: dtor)
//! - `C_cartridge` (5 functions: ctor, dtor, scalar deleting dtor, GameDone, SetShotgunShell)
//! - `C_crash_obj` (9 functions: CollsOff, CreateActor, ctor, dtor, scalar deleting dtor, Init, GameDone,
//!   SetModelFileName, DestroyOuterMostCrashObject)
//! - `C_detector` (3 functions: GameDone, Hit, CreateColls)

use std::cmp::Ordering;
use std::collections::HashSet;
use std::f32::consts::{FRAC_PI_2, PI};
use std::ops::{Add, Neg, Sub};

// ============================================================================
// Constants (matching mafia-re headers)
// ============================================================================

/// Zero-epsilon threshold (`ls3df/ls3df.h`: `MRG_ZERO`).
pub const MRG_ZERO: f32 = 1e-8;
/// Maximum hierarchy recursion depth to guard against cyclic or pathological frame trees.
pub const MAX_DEPTH: usize = 256;
/// Safety upper bound for active blood drops in `BloodManager`.
pub const MAX_BLOOD_DROPS: usize = 65_536;
/// Safety upper bound for dynamic collisions created by a single `Detector`.
pub const MAX_DETECTOR_COLLS: usize = 4_096;
/// Default gravitational acceleration (m/s^2) used by `C_PhThing`.
pub const DEFAULT_GRAVITY: f32 = 9.81;

// Actor type identifiers (`C_actor.h`).
pub const ACTOR_ACTOR: i32 = 1;
pub const ACTOR_PLAYER: i32 = 2;
pub const ACTOR_CAR: i32 = 4;
pub const ACTOR_DETECTOR: i32 = 5;
pub const ACTOR_BOTTLE: i32 = 0x0a;
pub const ACTOR_CARTRIDGE: i32 = 0x10;
pub const ACTOR_DROP_OUT: i32 = 0x11;
pub const ACTOR_CRASH_OBJ: i32 = 0x1a;
pub const ACTOR_ENTITY: i32 = 0x1b;
pub const ACTOR_BOX_NEW: i32 = 0x23;

// Actor states (`C_actor.h`).
pub const ACTSTATE_ACTIVE: i32 = 0;
pub const ACTSTATE_INACTIVE: i32 = 1;
pub const ACTSTATE_NONE: i32 = 2;

// Actor cutscene flags (`C_actor.h`).
pub const ACTF_CUTSCENE_PLAYED: u32 = 0x1;
pub const ACTF_CUTSCENE_RECORDED: u32 = 0x2;
pub const ACTF_CUTSCENE_PLAY: u32 = 0x4;
pub const ACTF_CUTSCENE_RECORD: u32 = 0x8;
pub const ACTF_CUTSCENE: u32 = 0x10;

// Hit types (`C_actor.h`).
pub const HIT_SHOT: i32 = 0;
pub const HIT_STROKE: i32 = 1;
pub const HIT_EXPLOSION: i32 = 2;
pub const HIT_FIRE: i32 = 3;
pub const HIT_DOG_BITE: i32 = 4;
pub const HIT_IN_CAR: i32 = 5;
pub const HIT_LANDING: i32 = 6;
pub const HIT_AIRPLANE: i32 = 7;
pub const HIT_CAR: i32 = 8;

// Collision flags and types (`g_colls.h`).
pub const COLF_ALL: u32 = 0xffff_ffff;
pub const COLF2_SHOT_PASS_HALF: u32 = 0x0020_0000;
pub const COLF2_SHOT_PASS: u32 = 0x0040_0000;
pub const COLLHF_DISABLED: u32 = 0x20;
pub const COLLHF_DYNAMIC: u32 = 0x40;
pub const DYNCOLL_OBB: u32 = 0x40;
pub const DYNCOLL_SPHERE: u32 = 0x42;
pub const DYNCOLLF_UPPER: u32 = 0x2;
pub const DYNCOLLF_BOTTLE: u32 = 0x400;
pub const DYNCOLLF_TRIGGER: u32 = 0x4000;

// PhThing types (`C_PhThings.h`).
pub const PHTHING_WHEEL: i32 = 1;
pub const PHTHING_BOX: i32 = 2;

// DropOut kinds and arena capacity (`C_DropOut.h`).
pub const DROPOUT_WHEEL: i32 = 1;
pub const DROPOUT_BUMPER: i32 = 2;
pub const DROPOUT_LIGHT: i32 = 3;
pub const DROPOUT_SPZ: i32 = 4;
pub const DROPOUT_MIRROR: i32 = 5;
pub const DROPOUT_WING: i32 = 6;
pub const DROPOUT_DOOR: i32 = 7;
pub const DROPOUT_LIGHT_WEIGHT: f32 = 5.0;
pub const DROPOUT_SOUND_LIGHT: i32 = 13;
pub const DROPOUT_SOUND_HEAVY: i32 = 7;
pub const DROPOUT_ARENA_SIZE: usize = 15;

// Bottle savegame constants (`C_actor.h`, `C_bottle.h`).
pub const ACTOR_SAVEGAME_SIZE: usize = 0x0d;
pub const BOTTLE_SAVEGAME_VERSION: u8 = 1;
pub const BOTTLE_SAVEGAME_SIZE: usize = 0x53;

// Crash object flags (`C_crash_obj.h`).
pub const CRASHF_HEALTH: u32 = 0x1;
pub const CRASHF_GLASS: u32 = 0x2;
pub const CRASHF_DEBRIS: u32 = 0x4;
pub const CRASHF_FIRE: u32 = 0x8;
pub const CRASHF_SPARKS: u32 = 0x10;
pub const CRASHF_EXPLODE: u32 = 0x20;
pub const CRASHF_MODEL: u32 = 0x40;
pub const CRASHF_PARTICLE: u32 = 0x80;
pub const CRASHF_DESTROY: u32 = 0x8000;

// Detector script command and event constants (`C_program.h`).
pub const CMD_DETECTOR_WAITFORHIT: i32 = 33;
pub const EVENT_DETECTOR_HIT: i32 = 60_005;

// ============================================================================
// Identifiers & Deterministic RNG
// ============================================================================

/// Strongly-typed actor identifier.
pub type ActorId = u32;
/// Strongly-typed scene frame index.
pub type FrameId = usize;
/// Strongly-typed dynamic collision object identifier.
pub type CollId = usize;
/// Strongly-typed using-object identifier.
pub type UsingObjectId = u32;

/// Deterministic PRNG mirroring Mafia's `rnd()` in `[0.0, 1.0]`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DeterministicRng {
    state: u32,
}

impl DeterministicRng {
    /// Creates a new generator with the given seed (zero is remapped to a non-zero default).
    pub fn new(seed: u32) -> Self {
        Self {
            state: if seed == 0 { 0x6d2b_79f5 } else { seed },
        }
    }

    /// Returns a deterministic float in `[0.0, 1.0]`.
    pub fn next_unit(&mut self) -> f32 {
        self.state = self
            .state
            .wrapping_mul(1_664_525)
            .wrapping_add(1_013_904_223);
        let sample = (self.state >> 16) & 0x7fff;
        (sample as f32) / 32_767.0
    }
}

impl Default for DeterministicRng {
    fn default() -> Self {
        Self::new(0x6d2b_79f5)
    }
}

// ============================================================================
// Math Primitives (LS3DF Row-Vector Convention)
// ============================================================================

/// 3D vector matching LS3DF `S_vector`.
#[derive(Debug, Clone, Copy, PartialEq)]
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
    pub const Y: Self = Self {
        x: 0.0,
        y: 1.0,
        z: 0.0,
    };

    pub const fn new(x: f32, y: f32, z: f32) -> Self {
        Self { x, y, z }
    }

    pub fn is_finite(self) -> bool {
        self.x.is_finite() && self.y.is_finite() && self.z.is_finite()
    }

    pub fn sanitize(self) -> Self {
        if self.is_finite() {
            self
        } else {
            Self::ZERO
        }
    }

    pub fn scale(self, s: f32) -> Self {
        if !s.is_finite() || !self.is_finite() {
            return Self::ZERO;
        }
        Self::new(self.x * s, self.y * s, self.z * s)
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
        self.dot(self)
    }

    pub fn magnitude(self) -> f32 {
        let sq = self.square();
        if !sq.is_finite() || sq <= 0.0 {
            0.0
        } else {
            sq.sqrt()
        }
    }

    pub fn normalized(self) -> Self {
        let len = self.magnitude();
        if !len.is_finite() || len <= MRG_ZERO {
            Self::ZERO
        } else {
            self.scale(1.0 / len)
        }
    }

    /// Angle in radians between `self` and `other`, matching LS3DF `S_vector::AngleTo`.
    pub fn angle_to(self, other: Self) -> f32 {
        let denom = self.magnitude() * other.magnitude();
        if !denom.is_finite() || denom < MRG_ZERO {
            return 0.0;
        }
        let cos_val = (self.dot(other) / denom).clamp(-1.0, 1.0);
        if !cos_val.is_finite() {
            return 0.0;
        }
        cos_val.acos()
    }

    /// Transforms `self` as a row vector by a 4x4 LS3DF affine matrix (`S_vector::operator*=(S_matrix)`).
    pub fn transform_matrix(self, mat: &Mat4) -> Self {
        let m = &mat.m;
        let fx = self.x * m[0][0] + self.y * m[1][0] + self.z * m[2][0] + m[3][0];
        let fy = self.x * m[0][1] + self.y * m[1][1] + self.z * m[2][1] + m[3][1];
        let fz = self.x * m[0][2] + self.y * m[1][2] + self.z * m[2][2] + m[3][2];
        Self::new(fx, fy, fz).sanitize()
    }
}

impl Default for Vec3 {
    fn default() -> Self {
        Self::ZERO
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

impl Neg for Vec3 {
    type Output = Self;

    fn neg(self) -> Self {
        Self::new(-self.x, -self.y, -self.z)
    }
}

/// Quaternion matching LS3DF `S_quat` (`s` scalar + `v` vector part).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Quat {
    pub s: f32,
    pub v: Vec3,
}

impl Quat {
    pub const IDENTITY: Self = Self {
        s: 1.0,
        v: Vec3::ZERO,
    };

    /// Constructs a normalized rotation quaternion from `axis` and `angle` (LS3DF `S_quat::Make`).
    pub fn make(axis: Vec3, angle: f32) -> Self {
        if !axis.is_finite() || !angle.is_finite() {
            return Self::IDENTITY;
        }
        let half = angle * 0.5;
        let s = half.cos();
        let v = axis.scale(half.sin());
        let sq = v.x * v.x + v.y * v.y + v.z * v.z + s * s;
        if !sq.is_finite() || sq < MRG_ZERO {
            return Self::IDENTITY;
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

    /// Converts to a 4x4 LS3DF rotation matrix (`S_quat::RotationMatrix`).
    pub fn rotation_matrix(self) -> Mat4 {
        if !self.s.is_finite() || !self.v.is_finite() || self.s.abs() >= 1.0 {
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
}

impl Default for Quat {
    fn default() -> Self {
        Self::IDENTITY
    }
}

/// 4x4 row-major matrix matching LS3DF `S_matrix`.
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

    pub fn row3_vec(self, row: usize) -> Vec3 {
        if row >= 4 {
            return Vec3::ZERO;
        }
        Vec3::new(self.m[row][0], self.m[row][1], self.m[row][2])
    }

    pub fn set_translation(&mut self, pos: Vec3) {
        let p = pos.sanitize();
        self.m[3][0] = p.x;
        self.m[3][1] = p.y;
        self.m[3][2] = p.z;
    }

    pub fn zero_translation(&mut self) {
        self.m[3][0] = 0.0;
        self.m[3][1] = 0.0;
        self.m[3][2] = 0.0;
    }

    pub fn is_finite(&self) -> bool {
        self.m
            .iter()
            .all(|row| row.iter().all(|value| value.is_finite()))
    }

    /// Computes the inverse of an affine/4x4 matrix; returns `IDENTITY` if singular or non-finite.
    pub fn invert(&self) -> Self {
        if !self.is_finite() {
            return Self::IDENTITY;
        }
        let m = &self.m;
        let mut aug = [[0.0_f64; 8]; 4];
        for r in 0..4 {
            for c in 0..4 {
                aug[r][c] = f64::from(m[r][c]);
            }
            aug[r][r + 4] = 1.0;
        }

        for col in 0..4 {
            let mut pivot_row = col;
            let mut pivot_abs = aug[col][col].abs();
            for (r, row_data) in aug.iter().enumerate().skip(col + 1) {
                let cand = row_data[col].abs();
                if cand > pivot_abs {
                    pivot_abs = cand;
                    pivot_row = r;
                }
            }
            if !pivot_abs.is_finite() || pivot_abs < 1e-12 {
                return Self::IDENTITY;
            }
            if pivot_row != col {
                aug.swap(col, pivot_row);
            }
            let pivot = aug[col][col];
            for entry in &mut aug[col] {
                *entry /= pivot;
            }
            let pivot_row_vals = aug[col];
            for (r, row_data) in aug.iter_mut().enumerate() {
                if r == col {
                    continue;
                }
                let factor = row_data[col];
                if factor != 0.0 {
                    for (dst, src) in row_data.iter_mut().zip(pivot_row_vals.iter()) {
                        *dst -= factor * *src;
                    }
                }
            }
        }

        let mut out = Self::IDENTITY;
        for (r, aug_row) in aug.iter().enumerate() {
            for (c, dst) in out.m[r].iter_mut().enumerate() {
                let v = aug_row[c + 4] as f32;
                if !v.is_finite() {
                    return Self::IDENTITY;
                }
                *dst = v;
            }
        }
        out
    }
}

impl Default for Mat4 {
    fn default() -> Self {
        Self::IDENTITY
    }
}

/// Axis-aligned bounding box matching LS3DF `I3D_bbox`.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct BBox {
    pub min: Vec3,
    pub max: Vec3,
}

impl BBox {
    pub const fn new(min: Vec3, max: Vec3) -> Self {
        Self { min, max }
    }
}

/// Bounding sphere matching LS3DF `I3D_bsphere`.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct BSphere {
    pub pos: Vec3,
    pub radius: f32,
}

// ============================================================================
// Scene, Frame, Collision, and Game Host Models
// ============================================================================

/// Frame kind mirroring `I3D_FRAME_TYPE`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum FrameType {
    Null,
    #[default]
    Visual,
    Sector,
    Dummy,
    Target,
    Model,
    Other,
}

/// Scene frame node mirroring `I3D_frame` / `I3D_dummy` / `I3D_model`.
#[derive(Debug, Clone)]
pub struct FrameNode {
    pub name: String,
    pub frame_type: FrameType,
    pub ref_count: u32,
    pub parent: Option<FrameId>,
    pub children: Vec<FrameId>,
    pub pos: Vec3,
    pub rot: Quat,
    pub dir: Vec3,
    pub up_axis: Vec3,
    pub world_pos: Vec3,
    pub world_rot: Quat,
    pub world_scale: Vec3,
    pub matrix: Mat4,
    pub on: bool,
    pub property: Option<String>,
    pub hr_bbox: BBox,
    pub dummy_bbox: BBox,
    pub debustized: bool,
    pub bound_actor: Option<ActorId>,
    pub sector_updates: u32,
    pub update_count: u32,
    pub link_mode: u32,
}

impl FrameNode {
    pub fn new(name: impl Into<String>, frame_type: FrameType) -> Self {
        Self {
            name: name.into(),
            frame_type,
            ref_count: 1,
            parent: None,
            children: Vec::new(),
            pos: Vec3::ZERO,
            rot: Quat::IDENTITY,
            dir: Vec3::new(0.0, 0.0, 1.0),
            up_axis: Vec3::Y,
            world_pos: Vec3::ZERO,
            world_rot: Quat::IDENTITY,
            world_scale: Vec3::ONE,
            matrix: Mat4::IDENTITY,
            on: true,
            property: None,
            hr_bbox: BBox::new(Vec3::new(-0.5, -0.5, -0.5), Vec3::new(0.5, 0.5, 0.5)),
            dummy_bbox: BBox::new(Vec3::new(-0.5, -0.5, -0.5), Vec3::new(0.5, 0.5, 0.5)),
            debustized: false,
            bound_actor: None,
            sector_updates: 0,
            update_count: 0,
            link_mode: 0,
        }
    }
}

impl Default for FrameNode {
    fn default() -> Self {
        Self::new("", FrameType::Visual)
    }
}

/// Minimal scene hierarchy hosting frames and actor number allocation.
#[derive(Debug, Clone)]
pub struct SceneWorld {
    pub frames: Vec<FrameNode>,
    pub primary_sector: FrameId,
    pub active_camera_pos: Vec3,
    pub last_actor_number: u32,
}

impl SceneWorld {
    pub fn new() -> Self {
        let sector = FrameNode::new("PrimarySector", FrameType::Sector);
        Self {
            frames: vec![sector],
            primary_sector: 0,
            active_camera_pos: Vec3::ZERO,
            last_actor_number: 0,
        }
    }

    pub fn add_frame(&mut self, node: FrameNode) -> FrameId {
        let id = self.frames.len();
        self.frames.push(node);
        id
    }

    pub fn link_frame(&mut self, child: FrameId, parent: Option<FrameId>, mode: u32) {
        if child >= self.frames.len() {
            return;
        }
        if let Some(new_parent) = parent {
            if new_parent >= self.frames.len() || new_parent == child {
                return;
            }
            // Reject ancestor cycles: if `child` is already an ancestor of `new_parent`,
            // linking `child` under `new_parent` would create a cycle.
            let mut cur = self.frames[new_parent].parent;
            let mut steps = 0usize;
            while let Some(anc) = cur {
                if anc == child {
                    return;
                }
                steps += 1;
                if steps > self.frames.len() {
                    return;
                }
                cur = self.frames.get(anc).and_then(|f| f.parent);
            }
        }
        if let Some(old_parent) = self.frames[child].parent {
            if let Some(p) = self.frames.get_mut(old_parent) {
                p.children.retain(|&c| c != child);
            }
        }
        self.frames[child].parent = None;
        self.frames[child].link_mode = mode;
        if let Some(new_parent) = parent {
            self.frames[child].parent = Some(new_parent);
            if !self.frames[new_parent].children.contains(&child) {
                self.frames[new_parent].children.push(child);
            }
        }
    }

    pub fn detach_from_model(&mut self, model: FrameId, child: FrameId) {
        if let Some(m) = self.frames.get_mut(model) {
            m.children.retain(|&c| c != child);
        }
        if let Some(f) = self.frames.get_mut(child) {
            if f.parent == Some(model) {
                f.parent = None;
            }
        }
    }

    pub fn release_frame(&mut self, frame: FrameId) {
        if let Some(f) = self.frames.get_mut(frame) {
            f.ref_count = f.ref_count.saturating_sub(1);
        }
    }

    pub fn update_frame(&mut self, frame: FrameId) {
        if let Some(f) = self.frames.get_mut(frame) {
            f.update_count = f.update_count.saturating_add(1);
        }
    }

    pub fn set_frame_sector(&mut self, frame: FrameId) {
        if let Some(f) = self.frames.get_mut(frame) {
            f.sector_updates = f.sector_updates.saturating_add(1);
        }
    }

    pub fn set_frame_sector_pos(&mut self, frame: FrameId, pos: Vec3) {
        if let Some(f) = self.frames.get_mut(frame) {
            f.world_pos = pos.sanitize();
            f.sector_updates = f.sector_updates.saturating_add(1);
        }
    }

    pub fn debustize_frame(&mut self, frame: FrameId) {
        if let Some(f) = self.frames.get_mut(frame) {
            f.debustized = true;
        }
    }

    pub fn disable_target_children(&mut self, root: FrameId) {
        let mut visited = HashSet::new();
        let mut stack = vec![(root, 0usize)];
        while let Some((fid, depth)) = stack.pop() {
            if depth >= MAX_DEPTH || !visited.insert(fid) {
                continue;
            }
            let children = match self.frames.get(fid) {
                Some(f) => f.children.clone(),
                None => continue,
            };
            for cid in children {
                if let Some(cf) = self.frames.get_mut(cid) {
                    if cf.frame_type == FrameType::Target
                        && (cf.name == "targetE" || cf.name == "targetN")
                    {
                        cf.on = false;
                    }
                }
                if !visited.contains(&cid) {
                    stack.push((cid, depth.saturating_add(1)));
                }
            }
        }
    }

    /// Collects descendant `FrameType::Dummy` frames via bounded DFS.
    pub fn collect_dummy_descendants(&self, root: FrameId) -> Vec<FrameId> {
        let mut out = Vec::new();
        let mut visited = HashSet::new();
        let mut stack = vec![(root, 0usize)];
        while let Some((fid, depth)) = stack.pop() {
            if depth >= MAX_DEPTH || !visited.insert(fid) {
                continue;
            }
            let Some(node) = self.frames.get(fid) else {
                continue;
            };
            if fid != root && node.frame_type == FrameType::Dummy {
                out.push(fid);
            }
            for &child in node.children.iter().rev() {
                if !visited.contains(&child) {
                    stack.push((child, depth.saturating_add(1)));
                }
            }
        }
        out
    }
}

impl Default for SceneWorld {
    fn default() -> Self {
        Self::new()
    }
}

/// Dynamic collision entry matching `tDynamicCollObject` / `g_collision_header`.
#[derive(Debug, Clone, PartialEq)]
pub struct DynamicCollObject {
    pub id: CollId,
    pub coll_type: u32,
    pub flags: u32,
    pub bsphere: BSphere,
    pub bbox: BBox,
    pub matrix: Mat4,
    pub inv_matrix: Mat4,
    pub frame: Option<FrameId>,
    pub owner: Option<ActorId>,
    pub material: u8,
    pub inserted: bool,
    pub update_count: u32,
}

impl DynamicCollObject {
    pub fn new() -> Self {
        Self {
            id: 0,
            coll_type: 0,
            flags: 0,
            bsphere: BSphere::default(),
            bbox: BBox::default(),
            matrix: Mat4::IDENTITY,
            inv_matrix: Mat4::IDENTITY,
            frame: None,
            owner: None,
            material: 0,
            inserted: false,
            update_count: 0,
        }
    }
}

impl Default for DynamicCollObject {
    fn default() -> Self {
        Self::new()
    }
}

/// Result of a line-collision ray query.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LineCollisionHit {
    pub hit_pos: Vec3,
    pub normal: Vec3,
    pub flags: u32,
    pub material: u8,
    pub owner: Option<ActorId>,
}

/// Recorded static/dynamic collision query world.
#[derive(Debug, Clone)]
pub struct CollisionWorld {
    pub objects: Vec<DynamicCollObject>,
    pub next_coll_owner: Option<CollId>,
    pub static_hit_override: Option<LineCollisionHit>,
    pub line_v_hit_override: Option<LineCollisionHit>,
    pub last_test_flags: u32,
    pub last_test_from: Vec3,
    pub last_test_dir: Vec3,
}

impl CollisionWorld {
    pub fn new() -> Self {
        Self {
            objects: Vec::new(),
            next_coll_owner: None,
            static_hit_override: None,
            line_v_hit_override: None,
            last_test_flags: 0,
            last_test_from: Vec3::ZERO,
            last_test_dir: Vec3::ZERO,
        }
    }

    pub fn dyn_insert(&mut self, mut obj: DynamicCollObject) -> CollId {
        let id = self.objects.len();
        obj.id = id;
        obj.inserted = true;
        self.objects.push(obj);
        id
    }

    pub fn dyn_update(&mut self, id: CollId, bsphere: BSphere) {
        if let Some(obj) = self.objects.get_mut(id) {
            if obj.inserted {
                obj.bsphere = bsphere;
                obj.update_count = obj.update_count.saturating_add(1);
            }
        }
    }

    pub fn dyn_erase(&mut self, id: CollId) {
        if let Some(obj) = self.objects.get_mut(id) {
            obj.inserted = false;
        }
    }

    pub fn dyn_set_next_coll_owner(&mut self, owner: Option<CollId>) {
        self.next_coll_owner = owner;
    }

    pub fn find_colls_by_frame(&self, frame: FrameId) -> Vec<CollId> {
        self.objects
            .iter()
            .enumerate()
            .filter_map(|(idx, obj)| {
                if obj.frame == Some(frame) {
                    Some(idx)
                } else {
                    None
                }
            })
            .collect()
    }

    pub fn test_line_h_static(
        &mut self,
        from: Vec3,
        move_vec: Vec3,
        flags: u32,
    ) -> Option<LineCollisionHit> {
        self.last_test_from = from;
        self.last_test_dir = move_vec;
        self.last_test_flags = flags;
        self.static_hit_override
    }

    pub fn test_line_v(
        &mut self,
        from: Vec3,
        delta: Vec3,
        flags: u32,
        _extra: u32,
    ) -> Option<LineCollisionHit> {
        self.last_test_from = from;
        self.last_test_dir = delta;
        self.last_test_flags = flags;
        self.line_v_hit_override
    }
}

impl Default for CollisionWorld {
    fn default() -> Self {
        Self::new()
    }
}

/// Parameters emitted by `C_blood::Tick` to `C_game::CreateTrackEffect`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TrackEffectSpec {
    pub pos: Vec3,
    pub normal: Vec3,
    pub angle: f32,
    pub size: Vec3,
    pub depth: f32,
    pub texture: i32,
    pub flag_a: bool,
    pub alpha: f32,
    pub flag_b: bool,
    pub grow: bool,
}

/// Game/cutscene side-effect log and registries.
#[derive(Debug, Clone, Default)]
pub struct GameHooks {
    pub rewound_cutscene_actors: Vec<ActorId>,
    pub detached_cutscene_actors: Vec<ActorId>,
    pub invalidated_actors: Vec<(ActorId, bool)>,
    pub removed_temporary_actors: Vec<ActorId>,
    pub added_temporary_actors: Vec<ActorId>,
    pub pending_state_changes: Vec<(ActorId, i32)>,
    pub track_effects: Vec<TrackEffectSpec>,
    pub hydrants: Vec<FrameId>,
    pub removed_using_objects: Vec<UsingObjectId>,
}

impl GameHooks {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn rewind_actor(&mut self, actor: ActorId) {
        self.rewound_cutscene_actors.push(actor);
    }

    pub fn detach_actor(&mut self, actor: ActorId) {
        self.detached_cutscene_actors.push(actor);
    }

    pub fn invalidate_actor(&mut self, actor: ActorId, flag: bool) {
        self.invalidated_actors.push((actor, flag));
    }

    pub fn remove_temporary_actor(&mut self, actor: ActorId) {
        self.removed_temporary_actors.push(actor);
    }

    pub fn add_temporary_actor(&mut self, actor: ActorId) {
        self.added_temporary_actors.push(actor);
    }

    pub fn request_state_change(&mut self, actor: ActorId, new_state: i32) {
        self.pending_state_changes.push((actor, new_state));
    }

    pub fn create_track_effect(&mut self, spec: TrackEffectSpec) {
        self.track_effects.push(spec);
    }

    pub fn add_hydrant(&mut self, frame: FrameId) {
        self.hydrants.push(frame);
    }

    pub fn del_using_object(&mut self, id: UsingObjectId) {
        self.removed_using_objects.push(id);
    }
}

// ============================================================================
// Base Actor & PhThing State (matching C_actor / C_PhThing)
// ============================================================================

/// Shared base state for `C_actor`.
#[derive(Debug, Clone)]
pub struct ActorBase {
    pub id: ActorId,
    pub actor_type: i32,
    pub act_state: i32,
    pub act_flags: u32,
    pub not_saved: bool,
    pub number: u32,
    pub frame: Option<FrameId>,
    pub saved_pos: Vec3,
    pub saved_rot: Quat,
    pub saved_parent: Option<FrameId>,
    pub saved_on: bool,
    pub frame_actor_set: bool,
    pub pos: Vec3,
    pub dir: Vec3,
    pub unknown_6d: bool,
    pub ref_count: u16,
}

impl ActorBase {
    pub fn new(id: ActorId, actor_type: i32) -> Self {
        Self {
            id,
            actor_type,
            act_state: ACTSTATE_ACTIVE,
            act_flags: 0,
            not_saved: false,
            number: 0,
            frame: None,
            saved_pos: Vec3::ZERO,
            saved_rot: Quat::IDENTITY,
            saved_parent: None,
            saved_on: true,
            frame_actor_set: false,
            pos: Vec3::ZERO,
            dir: Vec3::new(0.0, 0.0, 1.0),
            unknown_6d: false,
            ref_count: 1,
        }
    }

    pub fn set_act_state(&mut self, state: i32) {
        self.act_state = state;
    }

    pub fn init(&mut self, frame: FrameId, scene: &mut SceneWorld) -> bool {
        let Some(node) = scene.frames.get(frame) else {
            return false;
        };
        if let Some(existing) = node.bound_actor {
            if existing != self.id {
                return false;
            }
        }
        self.frame = Some(frame);
        scene.last_actor_number = scene.last_actor_number.saturating_add(1);
        self.number = scene.last_actor_number;
        scene.disable_target_children(frame);
        true
    }

    pub fn game_init(&mut self, scene: &mut SceneWorld) {
        self.act_state = ACTSTATE_ACTIVE;
        self.not_saved = self.actor_type == ACTOR_ACTOR;
        if let Some(fid) = self.frame {
            if let Some(node) = scene.frames.get_mut(fid) {
                self.saved_pos = node.pos;
                self.saved_rot = node.rot;
                self.saved_parent = node.parent;
                self.saved_on = node.on;
                self.pos = node.world_pos;
                self.dir = node.dir;
                if node.bound_actor.is_some() {
                    self.frame_actor_set = false;
                } else {
                    node.bound_actor = Some(self.id);
                    self.frame_actor_set = true;
                }
            }
        }
    }

    pub fn game_done(&mut self, scene: &mut SceneWorld) {
        let Some(fid) = self.frame else {
            return;
        };
        if let Some(node) = scene.frames.get_mut(fid) {
            node.on = true;
        }
        scene.link_frame(fid, self.saved_parent, 0);
        if let Some(node) = scene.frames.get_mut(fid) {
            node.pos = self.saved_pos;
            node.rot = self.saved_rot;
            node.update_count = node.update_count.saturating_add(1);
            node.on = self.saved_on;
            if self.frame_actor_set && node.bound_actor == Some(self.id) {
                node.bound_actor = None;
            }
        }
    }

    pub fn save_game_get_size(&self, scene: &SceneWorld) -> usize {
        let mut size = ACTOR_SAVEGAME_SIZE;
        if self.actor_type == ACTOR_CAR {
            if let Some(fid) = self.frame {
                if let Some(node) = scene.frames.get(fid) {
                    for &cid in &node.children {
                        if let Some(child) = scene.frames.get(cid) {
                            if child.frame_type == FrameType::Model {
                                let base = child
                                    .name
                                    .rsplit('\\')
                                    .next()
                                    .unwrap_or(child.name.as_str());
                                size = size
                                    .saturating_add(2)
                                    .saturating_add(base.len())
                                    .saturating_add(2)
                                    .saturating_add(child.name.len());
                            }
                        }
                    }
                }
            }
        }
        size
    }
}

/// Surrounding actor contact entry (`C_PhThing::S_SURR_ACT`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SurrActor {
    pub pos: Vec3,
    pub actor: ActorId,
    pub time: i32,
}

/// Physical box configuration (`S_THING_BOX`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ThingBox {
    pub weight: f32,
    pub velocity: Vec3,
    pub friction: f32,
}

impl Default for ThingBox {
    fn default() -> Self {
        Self {
            weight: 10.0,
            velocity: Vec3::ZERO,
            friction: 0.45,
        }
    }
}

/// Physical wheel configuration (`S_THING_WHEEL` / `S_DROPOUT_WHEEL`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ThingWheel {
    pub radius: f32,
    pub width: f32,
    pub weight: f32,
    pub velocity: Vec3,
    pub friction: f32,
    pub rolling_friction: f32,
}

impl Default for ThingWheel {
    fn default() -> Self {
        Self {
            radius: 1.0,
            width: 1.0,
            weight: 10.0,
            velocity: Vec3::ZERO,
            friction: 0.5,
            rolling_friction: 0.01,
        }
    }
}

/// Drop-out box configuration (`S_DROPOUT_BOX`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DropOutBox {
    pub weight: f32,
    pub velocity: Vec3,
    pub friction: f32,
    pub kind: i32,
}

impl DropOutBox {
    pub fn as_thing_box(&self) -> ThingBox {
        ThingBox {
            weight: self.weight,
            velocity: self.velocity,
            friction: self.friction,
        }
    }
}

impl Default for DropOutBox {
    fn default() -> Self {
        Self {
            weight: 10.0,
            velocity: Vec3::ZERO,
            friction: 0.45,
            kind: 0,
        }
    }
}

/// Shared base state for `C_PhThing`.
#[derive(Debug, Clone)]
pub struct PhThingBase {
    pub actor: ActorBase,
    pub thing_type: i32,
    pub wake_resets_rest: bool,
    pub has_center_offset: bool,
    pub center_offset: Vec3,
    pub center: Vec3,
    pub rest_time: f32,
    pub still_time: i32,
    pub weight: f32,
    pub inv_inertia: Vec3,
    pub velocity: Vec3,
    pub friction: f32,
    pub rolling_friction: f32,
    pub gravity: f32,
    pub gravity_force: Vec3,
    pub contact_reach: f32,
    pub bounce: f32,
    pub stiffness: f32,
    pub width: f32,
    pub radius: f32,
    pub hit_sound: i32,
    pub hit_sound_restart: bool,
    pub material: i32,
    pub matrix: Mat4,
    pub inv_matrix: Mat4,
    pub rot_matrix: Mat4,
    pub inv_rot_matrix: Mat4,
    pub dir_x: Vec3,
    pub dir_y: Vec3,
    pub coll_id: Option<CollId>,
    pub has_sound: bool,
    pub surr_acts: Vec<SurrActor>,
}

impl PhThingBase {
    pub fn new(id: ActorId, actor_type: i32) -> Self {
        Self {
            actor: ActorBase::new(id, actor_type),
            thing_type: 0,
            wake_resets_rest: true,
            has_center_offset: false,
            center_offset: Vec3::ZERO,
            center: Vec3::ZERO,
            rest_time: 0.0,
            still_time: 0,
            weight: 10.0,
            inv_inertia: Vec3::ONE,
            velocity: Vec3::ZERO,
            friction: 0.5,
            rolling_friction: 0.01,
            gravity: DEFAULT_GRAVITY,
            gravity_force: Vec3::new(0.0, -DEFAULT_GRAVITY * 10.0, 0.0),
            contact_reach: 0.03,
            bounce: 1.05,
            stiffness: DEFAULT_GRAVITY * 10.0 * 37.037_04,
            width: 1.0,
            radius: 1.0,
            hit_sound: 0,
            hit_sound_restart: false,
            material: 0,
            matrix: Mat4::IDENTITY,
            inv_matrix: Mat4::IDENTITY,
            rot_matrix: Mat4::IDENTITY,
            inv_rot_matrix: Mat4::IDENTITY,
            dir_x: Vec3::new(1.0, 0.0, 0.0),
            dir_y: Vec3::Y,
            coll_id: None,
            has_sound: false,
            surr_acts: Vec::new(),
        }
    }

    pub fn init(&mut self, frame: FrameId, scene: &mut SceneWorld) -> bool {
        self.actor.init(frame, scene)
    }

    pub fn game_init(&mut self, scene: &mut SceneWorld, collision: &mut CollisionWorld) {
        self.actor.game_init(scene);
        let Some(fid) = self.actor.frame else {
            return;
        };
        let Some(node) = scene.frames.get(fid) else {
            return;
        };
        self.matrix = node.matrix;
        self.inv_matrix = self.matrix.invert();
        self.rot_matrix = self.matrix;
        self.rot_matrix.zero_translation();
        self.inv_rot_matrix = self.inv_matrix;
        self.inv_rot_matrix.zero_translation();
        self.dir_x = self.matrix.row3_vec(0);
        self.dir_y = self.matrix.row3_vec(1);
        self.actor.dir = self.matrix.row3_vec(2);
        self.actor.pos = node.world_pos;

        let bbox = node.hr_bbox;
        let max_sq = bbox.max.square();
        let min_sq = bbox.min.square();
        let sq = if max_sq.total_cmp(&min_sq) == Ordering::Greater {
            max_sq
        } else {
            min_sq
        };
        let sphere_radius = if !sq.is_finite() || sq < MRG_ZERO {
            0.0
        } else if (sq - 1.0).abs() < MRG_ZERO {
            1.0
        } else {
            sq.sqrt()
        };

        let mut coll = DynamicCollObject::new();
        coll.coll_type = DYNCOLL_OBB;
        coll.bsphere = BSphere {
            pos: self.actor.pos,
            radius: sphere_radius,
        };
        coll.bbox = bbox;
        coll.matrix = self.matrix;
        coll.inv_matrix = self.inv_matrix;
        coll.frame = Some(fid);
        coll.owner = Some(self.actor.id);
        self.coll_id = Some(collision.dyn_insert(coll));
    }

    pub fn game_done(&mut self, scene: &mut SceneWorld, collision: &mut CollisionWorld) {
        self.actor.game_done(scene);
        self.has_sound = false;
        if let Some(cid) = self.coll_id.take() {
            collision.dyn_erase(cid);
        }
        self.surr_acts.clear();
    }

    pub fn change_state(&mut self) {
        if self.actor.act_state == ACTSTATE_ACTIVE {
            if self.wake_resets_rest {
                self.rest_time = 0.0;
                self.still_time = 0;
            }
            self.wake_resets_rest = true;
        }
    }

    pub fn init_wheel(&mut self, wheel: &ThingWheel) {
        let weight = if wheel.weight.is_finite() && wheel.weight > MRG_ZERO {
            wheel.weight
        } else {
            1.0
        };
        let radius = if wheel.radius.is_finite() && wheel.radius > MRG_ZERO {
            wheel.radius
        } else {
            1.0
        };
        let width = if wheel.width.is_finite() && wheel.width >= 0.0 {
            wheel.width
        } else {
            1.0
        };
        self.weight = weight;
        self.radius = radius;
        self.width = width;
        let denom = radius * radius * weight * 0.5;
        let inv = if denom.is_finite() && denom > MRG_ZERO {
            let v = 1.0 / denom;
            if v.is_finite() {
                v
            } else {
                0.0
            }
        } else {
            0.0
        };
        self.inv_inertia = Vec3::new(inv, inv, inv);
        self.velocity = wheel.velocity.sanitize();
        if self.velocity.square() < 1e-5 {
            self.actor.set_act_state(ACTSTATE_INACTIVE);
        }
        self.friction = if wheel.friction.is_finite() {
            wheel.friction
        } else {
            0.5
        };
        let grav = if self.gravity.is_finite() {
            self.gravity
        } else {
            DEFAULT_GRAVITY
        };
        let gf_y = -weight * grav;
        self.gravity_force = Vec3::new(0.0, if gf_y.is_finite() { gf_y } else { 0.0 }, 0.0);
        self.rolling_friction = if wheel.rolling_friction.is_finite() {
            wheel.rolling_friction
        } else {
            0.01
        };
        self.contact_reach = 0.03;
        self.bounce = 1.05;
        self.thing_type = PHTHING_WHEEL;
        let stiffness = grav * weight * 37.037_04;
        self.stiffness = if stiffness.is_finite() {
            stiffness
        } else {
            0.0
        };
    }

    pub fn init_box(&mut self, box_cfg: &ThingBox, scene: &SceneWorld) {
        let weight = if box_cfg.weight.is_finite() && box_cfg.weight > MRG_ZERO {
            box_cfg.weight
        } else {
            1.0
        };
        self.weight = weight;
        self.friction = if box_cfg.friction.is_finite() {
            box_cfg.friction
        } else {
            0.45
        };
        self.velocity = box_cfg.velocity.sanitize();
        if self.velocity.square() < 1e-5 {
            self.actor.set_act_state(ACTSTATE_INACTIVE);
        }
        let bb = self
            .actor
            .frame
            .and_then(|fid| scene.frames.get(fid))
            .map(|n| n.hr_bbox)
            .unwrap_or_default();
        let bb_min = bb.min.sanitize();
        let bb_max = bb.max.sanitize();
        let raw_sx = (bb_max.x - bb_min.x).abs();
        let raw_sy = (bb_max.y - bb_min.y).abs();
        let raw_sz = (bb_max.z - bb_min.z).abs();
        let sx = if raw_sx.is_finite() { raw_sx } else { 0.0 };
        let sy = if raw_sy.is_finite() { raw_sy } else { 0.0 };
        let sz = if raw_sz.is_finite() { raw_sz } else { 0.0 };
        self.has_center_offset = true;
        self.center_offset = Vec3::new(
            sx * 0.5 + bb_min.x,
            sy * 0.5 + bb_min.y,
            sz * 0.5 + bb_min.z,
        )
        .sanitize();
        let a = sx + 0.05;
        let b = sy + 0.05;
        let c = sz + 0.05;
        let non_cubic = (a / b > 2.0)
            || (a / b < 0.5)
            || (a / c > 2.0)
            || (a / c < 0.5)
            || (c / b > 2.0)
            || (c / b < 0.5);
        let safe_inv = |denom: f32| -> f32 {
            if denom.is_finite() && denom > MRG_ZERO {
                let v = 1.0 / denom;
                if v.is_finite() {
                    v
                } else {
                    0.0
                }
            } else {
                0.0
            }
        };
        if !non_cubic {
            let avg = (a + b + c) / 3.0;
            let denom = avg * avg * weight / 3.0;
            let inv = safe_inv(denom);
            self.inv_inertia = Vec3::new(inv, inv, inv);
        } else {
            let ix_denom = (b * b + c * c) * weight / 12.0;
            let iy_denom = (a * a + c * c) * weight / 12.0;
            let iz_denom = (a * a + b * b) * weight / 12.0;
            self.inv_inertia =
                Vec3::new(safe_inv(ix_denom), safe_inv(iy_denom), safe_inv(iz_denom));
        }
        let grav = if self.gravity.is_finite() {
            self.gravity
        } else {
            DEFAULT_GRAVITY
        };
        let gf_y = -weight * grav;
        self.gravity_force = Vec3::new(0.0, if gf_y.is_finite() { gf_y } else { 0.0 }, 0.0);
        self.thing_type = PHTHING_BOX;
    }
}

// ============================================================================
// 1. C_DropOut (7 functions: 0x43a30 .. 0x43f40)
// ============================================================================

/// Static arena shared by all `DropOut` instances (`C_DropOut::arena*` and `dropout_count`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DropOutArena {
    pub slots: Vec<Option<ActorId>>,
    pub arena_size: usize,
    pub arena_last: usize,
    pub dropout_count: usize,
    pub allocated: bool,
}

impl DropOutArena {
    pub fn new() -> Self {
        Self {
            slots: Vec::new(),
            arena_size: 0,
            arena_last: 0,
            dropout_count: 0,
            allocated: false,
        }
    }
}

impl Default for DropOutArena {
    fn default() -> Self {
        Self::new()
    }
}

/// Car part that falls off (`C_DropOut`, `ACTOR_DROP_OUT`).
#[derive(Debug, Clone)]
pub struct DropOut {
    pub ph: PhThingBase,
    pub kind: i32,
    pub fading: bool,
    pub destroyed: bool,
}

impl DropOut {
    /// Port of `C_DropOut::C_DropOut` (`Game.exe` VA `0x00443a30`, RVA `0x43a30`).
    ///
    /// Sets `ACTOR_DROP_OUT`, `kind = 0`, allocates the shared arena of `DROPOUT_ARENA_SIZE`
    /// when `dropout_count == 0`, and increments `dropout_count`.
    pub fn new(id: ActorId, arena: &mut DropOutArena) -> Self {
        if arena.dropout_count == 0 {
            arena.arena_size = DROPOUT_ARENA_SIZE;
            arena.slots = vec![None; DROPOUT_ARENA_SIZE];
            arena.arena_last = 0;
            arena.allocated = true;
        }
        arena.dropout_count = arena.dropout_count.saturating_add(1);
        Self {
            ph: PhThingBase::new(id, ACTOR_DROP_OUT),
            kind: 0,
            fading: false,
            destroyed: false,
        }
    }

    /// Port of `C_DropOut::~C_DropOut` (`Game.exe` VA `0x00443af0`, RVA `0x43af0`).
    ///
    /// Decrements `dropout_count` and frees the shared arena when the last part is destroyed.
    pub fn destroy(&mut self, arena: &mut DropOutArena) {
        if self.destroyed {
            return;
        }
        self.destroyed = true;
        arena.dropout_count = arena.dropout_count.saturating_sub(1);
        if arena.dropout_count == 0 && arena.allocated {
            arena.slots.clear();
            arena.arena_size = 0;
            arena.arena_last = 0;
            arena.allocated = false;
        }
    }

    /// Port of `C_DropOut::GameInit` (`Game.exe` VA `0x00443d10`, RVA `0x43d10`).
    pub fn game_init(&mut self, scene: &mut SceneWorld, collision: &mut CollisionWorld) {
        self.ph.game_init(scene, collision);
        self.ph.actor.not_saved = true;
        self.fading = false;
    }

    /// Port of `C_DropOut::GameDone` (`Game.exe` VA `0x00443d30`, RVA `0x43d30`).
    pub fn game_done(
        &mut self,
        scene: &mut SceneWorld,
        collision: &mut CollisionWorld,
        game: &mut GameHooks,
    ) {
        self.ph.game_done(scene, collision);
        if (self.ph.actor.act_flags & (ACTF_CUTSCENE_PLAYED | ACTF_CUTSCENE_RECORDED)) != 0 {
            game.rewind_actor(self.ph.actor.id);
            game.detach_actor(self.ph.actor.id);
        }
        if let Some(fid) = self.ph.actor.frame.take() {
            scene.link_frame(fid, None, 0);
            scene.release_frame(fid);
        }
    }

    /// Port of `C_DropOut::ChangeState` (`Game.exe` VA `0x00443dc0`, RVA `0x43dc0`).
    ///
    /// Returns the evicted oldest `ActorId` (if the arena was full on entering `ACTSTATE_INACTIVE`).
    pub fn change_state(
        &mut self,
        arena: &mut DropOutArena,
        game: &mut GameHooks,
    ) -> Option<ActorId> {
        self.ph.change_state();
        let state = self.ph.actor.act_state;
        let my_id = self.ph.actor.id;

        if state == ACTSTATE_INACTIVE {
            if (self.ph.actor.act_flags & ACTF_CUTSCENE_RECORDED) != 0 {
                return None;
            }
            if !arena.allocated || arena.arena_size == 0 || arena.slots.len() < arena.arena_size {
                return None;
            }
            let mut evicted = None;
            if arena.arena_last >= arena.arena_size {
                if let Some(oldest) = arena.slots[0] {
                    game.request_state_change(oldest, ACTSTATE_NONE);
                    evicted = Some(oldest);
                }
                if arena.arena_size > 1 {
                    arena.slots.copy_within(1..arena.arena_size, 0);
                }
                arena.arena_last = arena.arena_size - 1;
            }
            arena.slots[arena.arena_last] = Some(my_id);
            arena.arena_last = arena.arena_last.saturating_add(1);
            return evicted;
        }

        if state == ACTSTATE_NONE || state == ACTSTATE_ACTIVE {
            if arena.allocated && arena.arena_size > 0 {
                let bound = arena.arena_size.min(arena.slots.len());
                let mut i = bound;
                while i > 0 {
                    i -= 1;
                    if arena.slots[i] == Some(my_id) {
                        if i + 1 < bound {
                            arena.slots.copy_within((i + 1)..bound, i);
                        }
                        arena.slots[bound - 1] = None;
                        arena.arena_last = arena.arena_last.saturating_sub(1);
                    }
                }
            }
            if state == ACTSTATE_NONE {
                game.invalidate_actor(my_id, false);
                game.remove_temporary_actor(my_id);
            }
        }
        None
    }

    /// Port of `C_DropOut::InitWheel` (`Game.exe` VA `0x00443f30`, RVA `0x43f30`).
    pub fn init_wheel(&mut self, wheel: &ThingWheel) {
        self.ph.init_wheel(wheel);
    }

    /// Port of `C_DropOut::InitBox` (`Game.exe` VA `0x00443f40`, RVA `0x43f40`).
    pub fn init_box(&mut self, box_cfg: &DropOutBox, scene: &SceneWorld) {
        self.ph.init_box(&box_cfg.as_thing_box(), scene);
        self.kind = box_cfg.kind;
    }
}

// ============================================================================
// 2. C_blood & C_blood_manager (8 functions: 0x11e30 .. 0x12140, 0x1604f0)
// ============================================================================

/// Falling blood drop (`C_blood`, `C_blood.cpp`).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct BloodDrop {
    pub pos: Vec3,
    pub dir: Vec3,
    pub size: f32,
    pub texture: i32,
    pub grow: bool,
}

impl BloodDrop {
    pub fn new() -> Self {
        Self::default()
    }

    /// Port of `C_blood::Init` (`Game.exe` VA `0x00411fb0`, RVA `0x11fb0`).
    pub fn init(&mut self, pos: Vec3, dir: Vec3, size: f32, texture: i32, grow: bool) {
        self.pos = pos.sanitize();
        self.dir = dir.sanitize();
        self.size = if size.is_finite() { size } else { 0.0 };
        self.texture = texture;
        self.grow = grow;
    }

    /// Port of `C_blood::Tick` (`Game.exe` VA `0x00411e30`, RVA `0x11e30`).
    ///
    /// Advances the falling drop by `time` seconds (`-10 m/s^2`), returning `false` once
    /// it rises faster than `20 m/s` or strikes static level geometry (spawning a track decal).
    pub fn tick(
        &mut self,
        time: f32,
        collision: &mut CollisionWorld,
        game: &mut GameHooks,
        rng: &mut DeterministicRng,
    ) -> bool {
        if !time.is_finite() || time < 0.0 {
            return false;
        }
        self.dir.y -= 10.0 * time;
        if !self.dir.y.is_finite() || self.dir.y > 20.0 {
            return false;
        }
        let move_vec = self.dir.scale(time);
        if let Some(hit) =
            collision.test_line_h_static(self.pos, move_vec, COLF2_SHOT_PASS_HALF | COLF2_SHOT_PASS)
        {
            let track_pos = hit.hit_pos.add(hit.normal.scale(0.5));
            let track_normal = hit.normal.neg();
            let s = rng.next_unit() * 0.3 * self.size + 0.5;
            let angle = rng.next_unit() * 2.0 * PI;
            game.create_track_effect(TrackEffectSpec {
                pos: track_pos,
                normal: track_normal,
                angle,
                size: Vec3::new(s, s, 1.0),
                depth: 0.3,
                texture: self.texture,
                flag_a: true,
                alpha: 1.0,
                flag_b: true,
                grow: self.grow,
            });
            return false;
        }
        self.pos = self.pos.add(move_vec);
        true
    }
}

/// Manager for active falling blood drops (`C_blood_manager`, `C_blood.cpp`).
#[derive(Debug, Clone, PartialEq)]
pub struct BloodManager {
    pub bloods: Vec<BloodDrop>,
}

impl BloodManager {
    /// Port of `C_blood_manager::C_blood_manager` (`Game.exe` VA `0x005604f0`, RVA `0x1604f0`).
    pub fn new() -> Self {
        Self { bloods: Vec::new() }
    }

    /// Port of `C_blood_manager::~C_blood_manager` (`Game.exe` VA `0x00412000`, RVA `0x12000`).
    pub fn destroy(&mut self) {
        self.bloods.clear();
    }

    /// Port of `C_blood_manager::GameInit` (`Game.exe` VA `0x00412020`, RVA `0x12020`).
    pub fn game_init(&mut self) {
        self.bloods.clear();
    }

    /// Port of `C_blood_manager::GameDone` (`Game.exe` VA `0x00412050`, RVA `0x12050`).
    pub fn game_done(&mut self) {
        while self.bloods.pop().is_some() {}
    }

    /// Port of `C_blood_manager::Tick` (`Game.exe` VA `0x004120a0`, RVA `0x120a0`).
    pub fn tick(
        &mut self,
        time_ms: u32,
        collision: &mut CollisionWorld,
        game: &mut GameHooks,
        rng: &mut DeterministicRng,
    ) {
        let t = (time_ms as f32) * 0.001;
        let mut i = 0;
        while i < self.bloods.len() {
            if !self.bloods[i].tick(t, collision, game, rng) {
                self.bloods.swap_remove(i);
            } else {
                i += 1;
            }
        }
    }

    /// Port of `C_blood_manager::AddBlood` (`Game.exe` VA `0x00412140`, RVA `0x12140`).
    pub fn add_blood(&mut self, pos: Vec3, dir: Vec3, size: f32, texture: i32, grow: bool) {
        if self.bloods.len() >= MAX_BLOOD_DROPS {
            return;
        }
        let mut drop = BloodDrop::new();
        drop.init(pos, dir, size, texture, grow);
        self.bloods.push(drop);
    }
}

impl Default for BloodManager {
    fn default() -> Self {
        Self::new()
    }
}

// ============================================================================
// 3. C_bottle (10 functions: 0x12350 .. 0x13ac0)
// ============================================================================

/// Thrown bottle / base projectile physics (`C_bottle`, `ACTOR_BOTTLE`).
#[derive(Debug, Clone)]
pub struct Bottle {
    pub actor: ActorBase,
    pub move_dir: Vec3,
    pub speed: f32,
    pub fall_speed: f32,
    pub set_states: bool,
    pub bounce: f32,
    pub hit_normal: Vec3,
    pub rot_axis: Vec3,
    pub radius: f32,
    pub axis: Vec3,
    pub coll_id: Option<CollId>,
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

impl Bottle {
    /// Port of `C_bottle::C_bottle` (`Game.exe` VA `0x00412350`, RVA `0x12350`).
    pub fn new(id: ActorId) -> Self {
        let mut actor = ActorBase::new(id, ACTOR_BOTTLE);
        actor.unknown_6d = true;
        Self {
            actor,
            move_dir: Vec3::ZERO,
            speed: 0.0,
            fall_speed: 0.0,
            set_states: true,
            bounce: 0.4,
            hit_normal: Vec3::ZERO,
            rot_axis: Vec3::Y,
            radius: 0.0,
            axis: Vec3::Y,
            coll_id: None,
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

    /// Port of `C_bottle::~C_bottle` (`Game.exe` VA `0x004123b0`, RVA `0x123b0`).
    pub fn destroy(&mut self) {
        self.coll_id = None;
        self.hit_actor = None;
        self.moving = false;
    }

    /// Port of `C_bottle::Init` (`Game.exe` VA `0x004123c0`, RVA `0x123c0`).
    pub fn init(&mut self, frame: Option<FrameId>, scene: &mut SceneWorld) -> bool {
        let Some(fid) = frame else {
            return false;
        };
        if !self.actor.init(fid, scene) {
            return false;
        }
        scene.debustize_frame(fid);
        true
    }

    /// Port of `C_bottle::AI` (`Game.exe` VA `0x004123f0`, RVA `0x123f0`).
    pub fn ai(&mut self, time_ms: u32, collision: &mut CollisionWorld) {
        if !self.fall_speed.is_finite() || !self.speed.is_finite() {
            if self.set_states {
                self.actor.set_act_state(ACTSTATE_NONE);
            } else {
                self.moving = false;
            }
            return;
        }
        if self.fall_speed > 50.0 {
            if self.set_states {
                self.actor.set_act_state(ACTSTATE_NONE);
            } else {
                self.moving = false;
            }
            return;
        }
        if self.speed <= MRG_ZERO && self.fall_speed <= MRG_ZERO {
            if self.set_states {
                self.actor.set_act_state(ACTSTATE_INACTIVE);
            } else {
                self.moving = false;
            }
            return;
        }

        let from = self.actor.pos;
        let mut step = Vec3::new(0.0, -self.fall_speed, 0.0);
        if self.speed != 0.0 {
            step = step.add(self.move_dir.scale(self.speed));
        }
        let len = step.magnitude();
        let dist = len * ((time_ms as f32) / 1000.0);
        step = step.normalized().scale(dist);
        let mut ext = step.normalized().scale(self.radius);

        collision.dyn_set_next_coll_owner(self.coll_id);
        let mask = if self.level_only {
            COLF_ALL
        } else {
            DYNCOLLF_UPPER
        };
        let col = collision.test_line_v(from, step.add(ext), mask, 0);
        collision.dyn_set_next_coll_owner(None);

        self.hit_material = col.map_or(0, |c| i32::from(c.material));
        self.hit = col.is_some();

        if let Some(hit_info) = col {
            self.hit_actor = if (hit_info.flags & COLLHF_DYNAMIC) != 0 {
                hit_info.owner
            } else {
                None
            };
            self.bounces = self.bounces.saturating_add(1);
            let mut normal = hit_info.normal.sanitize();
            self.hit_normal = normal;

            ext = ext.neg();
            let angle = normal.angle_to(ext);
            ext = ext.normalized();
            if angle < PI {
                ext = ext.scale(self.radius);
            }
            self.actor.pos = hit_info.hit_pos.sanitize().add(ext);
            self.fall_speed = 0.0;

            if len < 3.0 && normal.angle_to(Vec3::Y) < 0.5 {
                self.speed = 0.0;
                self.fall_speed = 0.0;
                self.move_dir = Vec3::ZERO;
                self.hit = false;
            } else {
                self.speed = len * self.bounce;
                if step.angle_to(normal) < FRAC_PI_2 {
                    normal = normal.neg();
                }
                let step_n = step.normalized();
                let norm_n = normal.normalized();
                let mut reflected = norm_n.cross(step_n).scale(2.0);
                reflected = reflected.cross(norm_n).sub(step_n).normalized();
                self.move_dir = reflected;
                self.actor.pos = self.actor.pos.add(self.move_dir.scale(0.01));
            }
        } else {
            self.actor.pos = self.actor.pos.add(step);
            self.fall_speed += (f64::from(time_ms as f32) * 0.01) as f32;
        }

        let rot_angle = len * (time_ms as f32) / 2000.0;
        let q = Quat::make(self.rot_axis, rot_angle);
        let m = q.rotation_matrix();
        self.actor.dir = self.actor.dir.transform_matrix(&m);
        self.axis = self.axis.transform_matrix(&m);
    }

    /// Port of `C_bottle::Update` (`Game.exe` VA `0x00413040`, RVA `0x13040`).
    pub fn update(
        &mut self,
        _time_ms: u32,
        scene: &mut SceneWorld,
        collision: &mut CollisionWorld,
    ) {
        if let Some(fid) = self.actor.frame {
            if let Some(node) = scene.frames.get_mut(fid) {
                node.pos = self.actor.pos;
                node.world_pos = self.actor.pos;
                node.dir = self.actor.dir;
                node.up_axis = self.axis;
            }
            scene.update_frame(fid);
            scene.set_frame_sector(fid);
        }
        if self.use_coll {
            if let Some(cid) = self.coll_id {
                collision.dyn_update(
                    cid,
                    BSphere {
                        pos: self.actor.pos,
                        radius: self.radius,
                    },
                );
            }
        }
    }

    /// Port of `C_bottle::GameInit` (`Game.exe` VA `0x00413120`, RVA `0x13120`).
    pub fn game_init(
        &mut self,
        scene: &mut SceneWorld,
        collision: &mut CollisionWorld,
        rng: &mut DeterministicRng,
    ) {
        self.actor.game_init(scene);
        self.speed = 0.0;
        self.fall_speed = 0.0;
        self.hit_normal = Vec3::ZERO;
        self.rot_axis = Vec3::new(rng.next_unit(), rng.next_unit(), rng.next_unit());
        self.set_states = true;
        self.bounces = 0;
        self.hit = false;
        self.hit_material = 0;
        self.hit_actor = None;
        self.bounce = 0.4;
        self.level_only = false;

        if let Some(fid) = self.actor.frame {
            if let Some(node) = scene.frames.get(fid) {
                let size = node.hr_bbox.max.sub(node.hr_bbox.min);
                self.radius = node.world_scale.mul_components(size).magnitude() * 0.5;
                let mut m = node.matrix;
                m.zero_translation();
                self.axis = Vec3::Y.transform_matrix(&m);
            }
        }

        if self.use_coll {
            let mut coll = DynamicCollObject::new();
            coll.coll_type = DYNCOLL_SPHERE;
            coll.bsphere = BSphere {
                pos: self.actor.pos,
                radius: self.radius,
            };
            coll.frame = self.actor.frame;
            coll.owner = Some(self.actor.id);
            coll.flags = DYNCOLLF_BOTTLE;
            self.coll_id = Some(collision.dyn_insert(coll));
        }

        self.start_pos = self.actor.pos;
        self.start_motion = self.move_dir.scale(self.speed);
        self.start_fall_speed = self.fall_speed;
        self.unknown_124 = 0;
        self.actor.set_act_state(ACTSTATE_INACTIVE);
    }

    /// Port of `C_bottle::GameDone` (`Game.exe` VA `0x00413440`, RVA `0x13440`).
    pub fn game_done(&mut self, scene: &mut SceneWorld, collision: &mut CollisionWorld) {
        if self.use_coll {
            if let Some(cid) = self.coll_id.take() {
                collision.dyn_erase(cid);
            }
        }
        self.actor.game_done(scene);
    }

    /// Port of `C_bottle::SaveGameGetSize` (`Game.exe` VA `0x00413470`, RVA `0x13470`).
    pub fn save_game_get_size(&self, scene: &SceneWorld) -> usize {
        self.actor
            .save_game_get_size(scene)
            .saturating_add(BOTTLE_SAVEGAME_SIZE)
    }

    /// Port of `C_bottle::AbsoluteImpulse` (`Game.exe` VA `0x004136a0`, RVA `0x136a0`).
    pub fn absolute_impulse(&mut self, impulse: Vec3) {
        let v = impulse.sanitize();
        self.speed = v.magnitude();
        self.move_dir = v.normalized();
        self.fall_speed = 0.0;
        self.actor.set_act_state(ACTSTATE_ACTIVE);
    }

    /// Port of `C_bottle::Hit` (`Game.exe` VA `0x00413ac0`, RVA `0x13ac0`).
    ///
    /// Mirrors the PC build's in-place mutation of `v1` (`v1.y = |v1.y|`, `v1 *= 15.0`).
    pub fn hit(&mut self, hit_type: i32, v1: &mut Vec3, rng: &mut DeterministicRng) -> bool {
        match hit_type {
            HIT_SHOT | HIT_STROKE | HIT_EXPLOSION => {
                let mut v = v1.sanitize();
                v.y = v.y.abs();
                v = v.scale(15.0);
                *v1 = v;
                let motion = v.add(self.move_dir.scale(self.speed));
                self.rot_axis = Vec3::new(rng.next_unit(), rng.next_unit(), rng.next_unit());
                self.speed = motion.magnitude();
                self.move_dir = motion.normalized();
                self.actor.pos = self.actor.pos.add(self.hit_normal.scale(0.01));
                self.actor.set_act_state(ACTSTATE_ACTIVE);
            }
            _ => {}
        }
        true
    }
}

impl Default for Bottle {
    fn default() -> Self {
        Self::new(0)
    }
}

// ============================================================================
// 4. C_box_new (1 function: 0x167530)
// ============================================================================

/// Physical scene box or wheel (`C_box_new`, `ACTOR_BOX_NEW`).
#[derive(Debug, Clone)]
pub struct BoxNew {
    pub ph: PhThingBase,
    pub is_box: bool,
    pub radius: f32,
    pub width: f32,
    pub weight: f32,
    pub friction: f32,
    pub rolling_friction: f32,
    pub hit: bool,
    pub destroyed: bool,
}

impl BoxNew {
    pub fn new(id: ActorId) -> Self {
        Self {
            ph: PhThingBase::new(id, ACTOR_BOX_NEW),
            is_box: true,
            radius: 1.0,
            width: 1.0,
            weight: 10.0,
            friction: 0.5,
            rolling_friction: 0.01,
            hit: false,
            destroyed: false,
        }
    }

    /// Port of `C_box_new::~C_box_new` (`Game.exe` VA `0x00567530`, RVA `0x167530`).
    ///
    /// Releases base `C_PhThing` resources (sound, dynamic collision handle, surrounding actors).
    pub fn destroy(&mut self, collision: &mut CollisionWorld) {
        if self.destroyed {
            return;
        }
        self.destroyed = true;
        self.ph.has_sound = false;
        if let Some(cid) = self.ph.coll_id.take() {
            collision.dyn_erase(cid);
        }
        self.ph.surr_acts.clear();
    }
}

impl Default for BoxNew {
    fn default() -> Self {
        Self::new(0)
    }
}

// ============================================================================
// 5. C_cartridge (5 functions: 0x307d0, 0x30800, 0x30820, 0x30ad0, 0x30b50)
// ============================================================================

/// Ejected cartridge case or shotgun shell (`C_cartridge`, `ACTOR_CARTRIDGE`).
#[derive(Debug, Clone)]
pub struct Cartridge {
    pub bottle: Bottle,
    pub shotgun_shell: bool,
    pub destroyed: bool,
}

impl Cartridge {
    /// Port of `C_cartridge::C_cartridge` (`Game.exe` VA `0x004307d0`, RVA `0x307d0`).
    pub fn new(id: ActorId) -> Self {
        let mut bottle = Bottle::new(id);
        bottle.use_coll = false;
        bottle.actor.unknown_6d = false;
        bottle.actor.actor_type = ACTOR_CARTRIDGE;
        Self {
            bottle,
            shotgun_shell: false,
            destroyed: false,
        }
    }

    /// Port of `C_cartridge::~C_cartridge` (`Game.exe` VA `0x00430820`, RVA `0x30820`).
    pub fn destroy(&mut self) {
        if self.destroyed {
            return;
        }
        self.destroyed = true;
        self.bottle.destroy();
    }

    /// Port of `C_cartridge::`scalar deleting destructor'` (`Game.exe` VA `0x00430800`, RVA `0x30800`).
    ///
    /// Runs `destroy()` and returns `true` when bit 0 of `flags` requests deallocation.
    pub fn scalar_deleting_destroy(&mut self, flags: u32) -> bool {
        self.destroy();
        (flags & 1) != 0
    }

    /// Port of `C_cartridge::GameDone` (`Game.exe` VA `0x00430ad0`, RVA `0x30ad0`).
    ///
    /// Snapshots the current frame placement into `saved_*` before delegating to `C_bottle::GameDone`,
    /// leaving the cartridge case where it came to rest.
    pub fn game_done(&mut self, scene: &mut SceneWorld, collision: &mut CollisionWorld) {
        if let Some(fid) = self.bottle.actor.frame {
            if let Some(node) = scene.frames.get(fid) {
                self.bottle.actor.saved_pos = node.pos;
                self.bottle.actor.saved_rot = node.rot;
                self.bottle.actor.saved_parent = node.parent;
            }
        }
        self.bottle.game_done(scene, collision);
    }

    /// Port of `C_cartridge::SetShotgunShell` (`Game.exe` VA `0x00430b50`, RVA `0x30b50`).
    pub fn set_shotgun_shell(&mut self, on: bool) {
        self.shotgun_shell = on;
        if on {
            self.bottle.bounce = 0.2;
        }
    }
}

impl Default for Cartridge {
    fn default() -> Self {
        Self::new(0)
    }
}

// ============================================================================
// 6. C_crash_obj & Crash Helpers (9 functions: 0x30bb0 .. 0x32740)
// ============================================================================

/// Parses contiguous ASCII digits immediately following the first occurrence of `key` in `slice`.
fn parse_crash_digits_u32(slice: &[u8], key: u8) -> Option<u32> {
    let pos = slice.iter().position(|&b| b == key)?;
    let rest = slice.get(pos.saturating_add(1)..)?;
    let end = rest
        .iter()
        .position(|b| !b.is_ascii_digit())
        .unwrap_or(rest.len());
    let digits = &rest[..end];
    if digits.is_empty() {
        return Some(0);
    }
    let mut acc: u32 = 0;
    for &b in digits {
        acc = acc.saturating_mul(10).saturating_add(u32::from(b - b'0'));
    }
    Some(acc)
}

/// Parses contiguous ASCII digits following `key` as a finite `f32`.
fn parse_crash_digits_f32(slice: &[u8], key: u8) -> Option<f32> {
    let pos = slice.iter().position(|&b| b == key)?;
    let rest = slice.get(pos.saturating_add(1)..)?;
    let end = rest
        .iter()
        .position(|b| !b.is_ascii_digit())
        .unwrap_or(rest.len());
    let digits = &rest[..end];
    if digits.is_empty() {
        return Some(0.0);
    }
    let text = std::str::from_utf8(digits).ok()?;
    let val = text.parse::<f32>().ok()?;
    if val.is_finite() {
        Some(val)
    } else {
        Some(0.0)
    }
}

/// Port of `` `ModelColiisionsOFF'::`2'::S_hlp::CollsOff `` (`Game.exe` VA `0x00430bb0`, RVA `0x30bb0`).
///
/// Disables all collisions owned by `frame` and its children recursively (depth-bounded).
pub fn model_collisions_off_colls_off(
    frame: FrameId,
    scene: &SceneWorld,
    collision: &mut CollisionWorld,
) {
    fn visit(
        frame: FrameId,
        depth: usize,
        visited: &mut HashSet<FrameId>,
        scene: &SceneWorld,
        collision: &mut CollisionWorld,
    ) {
        if depth >= MAX_DEPTH || !visited.insert(frame) {
            return;
        }
        let colls = collision.find_colls_by_frame(frame);
        for cid in colls {
            if let Some(obj) = collision.objects.get_mut(cid) {
                obj.flags |= COLLHF_DISABLED;
            }
        }
        let Some(node) = scene.frames.get(frame) else {
            return;
        };
        let mut c = node.children.len();
        while c > 0 {
            c -= 1;
            let child = node.children[c];
            visit(child, depth.saturating_add(1), visited, scene, collision);
        }
    }

    let mut visited = HashSet::new();
    visit(frame, 0, &mut visited, scene, collision);
}

/// Breakable crash object piece (`C_crash_obj`, `ACTOR_CRASH_OBJ`).
#[derive(Debug, Clone)]
pub struct CrashObj {
    pub ph: PhThingBase,
    pub flags: u32,
    pub health: f32,
    pub piece_weight: f32,
    pub crash_number: u8,
    pub model_name: Option<String>,
    pub crash_dir: Vec3,
    pub crash_pos: Vec3,
    pub power: f32,
    pub particle: u8,
    pub material_id: u8,
    pub has_physics: bool,
    pub destroyed: bool,
}

impl CrashObj {
    /// Port of `C_crash_obj::C_crash_obj` (`Game.exe` VA `0x00431b40`, RVA `0x31b40`).
    pub fn new(id: ActorId) -> Self {
        Self {
            ph: PhThingBase::new(id, ACTOR_CRASH_OBJ),
            flags: 0,
            health: 0.0,
            piece_weight: 10.0,
            crash_number: 0,
            model_name: None,
            crash_dir: Vec3::ZERO,
            crash_pos: Vec3::ZERO,
            power: 0.0,
            particle: 0,
            material_id: 0,
            has_physics: true,
            destroyed: false,
        }
    }

    /// Port of `C_crash_obj::~C_crash_obj` (`Game.exe` VA `0x00431bd0`, RVA `0x31bd0`).
    pub fn destroy(&mut self) {
        if self.destroyed {
            return;
        }
        self.destroyed = true;
        self.model_name = None;
        self.ph.surr_acts.clear();
        self.ph.coll_id = None;
    }

    /// Port of `C_crash_obj::`scalar deleting destructor'` (`Game.exe` VA `0x00431bb0`, RVA `0x31bb0`).
    pub fn scalar_deleting_destroy(&mut self, flags: u32) -> bool {
        self.destroy();
        (flags & 1) != 0
    }

    /// Port of `C_crash_obj::Init` (`Game.exe` VA `0x004320f0`, RVA `0x320f0`).
    ///
    /// Parses the frame property string after the first `;` (up to any second `;`),
    /// populates `CRASHF_*` flags and numeric parameters, and clears the frame property.
    pub fn init(&mut self, frame: FrameId, scene: &mut SceneWorld, game: &mut GameHooks) -> bool {
        if !self.ph.init(frame, scene) {
            return false;
        }
        self.flags = 0;
        self.health = 0.0;
        self.has_physics = true;

        let prop_bytes: Vec<u8> = scene
            .frames
            .get(frame)
            .and_then(|n| n.property.as_deref())
            .map(|s| s.as_bytes().to_vec())
            .unwrap_or_default();

        if let Some(first_semi) = prop_bytes.iter().position(|&b| b == b';') {
            let after_first = &prop_bytes[first_semi..];
            let end_rel = after_first
                .get(1..)
                .and_then(|tail| tail.iter().position(|&b| b == b';'))
                .map(|idx| idx.saturating_add(1))
                .unwrap_or(after_first.len());
            let upper: Vec<u8> = after_first[..end_rel]
                .iter()
                .map(|b| b.to_ascii_uppercase())
                .collect();

            if upper.contains(&b'G') {
                self.flags |= CRASHF_GLASS;
            }
            if upper.contains(&b'D') {
                self.flags |= CRASHF_DEBRIS;
            }
            if upper.contains(&b'F') {
                self.flags |= CRASHF_FIRE;
            }
            if upper.contains(&b'S') {
                self.flags |= CRASHF_SPARKS;
            }
            if upper.contains(&b'E') {
                self.flags |= CRASHF_EXPLODE;
            }
            if upper.contains(&b'+') {
                self.flags |= CRASHF_MODEL;
            }
            if upper.contains(&b'H') {
                game.add_hydrant(frame);
            }
            if upper.contains(&b'Z') {
                self.has_physics = false;
            }
            if let Some(val) = parse_crash_digits_f32(&upper, b'X') {
                self.flags |= CRASHF_HEALTH;
                self.health = val;
            }
            if let Some(val) = parse_crash_digits_f32(&upper, b'M') {
                self.piece_weight = val;
            }
            if let Some(val) = parse_crash_digits_u32(&upper, b'N') {
                self.material_id = (val & 0xff) as u8;
            }
            if let Some(val) = parse_crash_digits_u32(&upper, b'L') {
                self.flags |= CRASHF_PARTICLE;
                self.particle = (val & 0xff) as u8;
            }
            if let Some(val) = parse_crash_digits_u32(&upper, b'I') {
                self.ph.hit_sound = val as i32;
            }
            if let Some(val) = parse_crash_digits_u32(&upper, b'V') {
                self.ph.material = val as i32;
            }
            if let Some(val) = parse_crash_digits_u32(&upper, b'T') {
                self.ph.hit_sound_restart = val != 0;
            }
        }

        if let Some(node) = scene.frames.get_mut(frame) {
            node.property = None;
        }
        true
    }

    /// Port of `C_crash_obj::GameDone` (`Game.exe` VA `0x00432470`, RVA `0x32470`).
    pub fn game_done(
        &mut self,
        scene: &mut SceneWorld,
        collision: &mut CollisionWorld,
        crash_count: &mut usize,
    ) {
        self.ph.game_done(scene, collision);
        self.model_name = None;
        if let Some(fid) = self.ph.actor.frame {
            scene.link_frame(fid, None, 0);
            scene.release_frame(fid);
        }
        *crash_count = crash_count.saturating_sub(1);
    }

    /// Port of `C_crash_obj::SetModelFileName` (`Game.exe` VA `0x004326d0`, RVA `0x326d0`).
    pub fn set_model_file_name(&mut self, name: Option<&str>) {
        self.model_name = None;
        if let Some(n) = name {
            if (self.flags & CRASHF_MODEL) != 0 {
                self.model_name = Some(n.to_owned());
            }
        }
    }

    /// Port of `C_crash_obj::DestroyOuterMostCrashObject` (`Game.exe` VA `0x00432740`, RVA `0x32740`).
    ///
    /// Scans `temporary_actors` in reverse order and sets `CRASHF_DESTROY` on the crash object
    /// with the largest squared distance from `camera_pos`. Returns its slice index if found.
    pub fn destroy_outer_most_crash_object(
        crash_count: usize,
        camera_pos: Vec3,
        temporary_actors: &mut [CrashObj],
        scene: &SceneWorld,
    ) -> Option<usize> {
        if crash_count == 0 || !camera_pos.is_finite() {
            return None;
        }
        let mut farthest_idx: Option<usize> = None;
        let mut farthest_dist: f32 = -1.0;

        let mut i = temporary_actors.len();
        while i > 0 {
            i -= 1;
            let act = &temporary_actors[i];
            if act.ph.actor.actor_type != ACTOR_CRASH_OBJ {
                continue;
            }
            let Some(fid) = act.ph.actor.frame else {
                continue;
            };
            let Some(node) = scene.frames.get(fid) else {
                continue;
            };
            let dist = camera_pos.sub(node.world_pos).square();
            if dist.is_finite() && dist.total_cmp(&farthest_dist) == Ordering::Greater {
                farthest_dist = dist;
                farthest_idx = Some(i);
            }
        }

        if let Some(idx) = farthest_idx {
            temporary_actors[idx].flags |= CRASHF_DESTROY;
        }
        farthest_idx
    }
}

impl Default for CrashObj {
    fn default() -> Self {
        Self::new(0)
    }
}

/// Parameters for `create_crash_actors_create_actor` (`S_hlp::CreateActor`).
#[derive(Debug, Clone)]
pub struct CreateCrashActorArgs<'a> {
    pub model: FrameId,
    pub root: Option<FrameId>,
    pub name: &'a str,
    pub number: u8,
    pub power: f32,
    pub physics: bool,
}

/// Port of `` `CreateCrashActors'::`2'::S_hlp::CreateActor `` (`Game.exe` VA `0x004311d0`, RVA `0x311d0`).
///
/// Recursively traverses a crash model's frame hierarchy in reverse child order, detaching each
/// `FrameType::Visual` frame into the primary sector and creating a configured `CrashObj`.
#[allow(clippy::too_many_arguments)]
pub fn create_crash_actors_create_actor(
    frame: FrameId,
    dir: Vec3,
    is_root: bool,
    args: &CreateCrashActorArgs<'_>,
    next_actor_id: &mut ActorId,
    scene: &mut SceneWorld,
    game: &mut GameHooks,
    objs: &mut Vec<CrashObj>,
) {
    #[allow(clippy::too_many_arguments)]
    fn visit(
        frame: FrameId,
        dir: Vec3,
        mut is_root: bool,
        depth: usize,
        visited: &mut HashSet<FrameId>,
        args: &CreateCrashActorArgs<'_>,
        next_actor_id: &mut ActorId,
        scene: &mut SceneWorld,
        game: &mut GameHooks,
        objs: &mut Vec<CrashObj>,
    ) {
        if depth >= MAX_DEPTH || frame >= scene.frames.len() || !visited.insert(frame) {
            return;
        }
        if !is_root {
            is_root = args.root == Some(frame);
        }
        let child_dir = if is_root { dir.scale(0.6) } else { dir };

        let children = scene.frames[frame].children.clone();
        let mut i = children.len();
        while i > 0 {
            i -= 1;
            visit(
                children[i],
                child_dir,
                is_root,
                depth.saturating_add(1),
                visited,
                args,
                next_actor_id,
                scene,
                game,
                objs,
            );
        }

        if scene.frames[frame].frame_type != FrameType::Visual {
            return;
        }

        scene.frames[frame].ref_count = scene.frames[frame].ref_count.saturating_add(1);
        scene.detach_from_model(args.model, frame);
        let primary_sector = scene.primary_sector;
        scene.link_frame(frame, Some(primary_sector), 1);
        let world_pos = scene.frames[frame].world_pos;
        scene.set_frame_sector_pos(frame, world_pos);
        scene.update_frame(frame);

        let id = *next_actor_id;
        *next_actor_id = next_actor_id.saturating_add(1);
        let mut obj = CrashObj::new(id);
        if obj.init(frame, scene, game) {
            obj.has_physics &= args.physics;
            let weight = obj.piece_weight;
            let velocity = if is_root && obj.has_physics {
                let power = if args.power.is_finite() {
                    args.power
                } else {
                    0.0
                };
                let scaled = dir.normalized().scale(power * 0.5);
                if weight.is_finite() && weight.abs() > MRG_ZERO {
                    scaled.scale(1.0 / weight)
                } else {
                    Vec3::ZERO
                }
            } else {
                Vec3::ZERO
            };
            let box_cfg = ThingBox {
                weight,
                velocity,
                friction: 0.45,
            };
            obj.ph.init_box(&box_cfg, scene);
            obj.set_model_file_name(Some(args.name));
            obj.crash_number = args.number;
            game.add_temporary_actor(obj.ph.actor.id);
            obj.health -= 2.0;
            objs.push(obj);
        } else {
            obj.destroy();
            scene.link_frame(frame, None, 0);
            scene.release_frame(frame);
        }
    }

    let mut visited = HashSet::new();
    visit(
        frame,
        dir.sanitize(),
        is_root,
        0,
        &mut visited,
        args,
        next_actor_id,
        scene,
        game,
        objs,
    );
}

// ============================================================================
// 7. C_detector (3 functions: 0x32a80, 0x33020, 0x330b0)
// ============================================================================

/// Script instruction entry (`C_program::S_instruction`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScriptInstruction {
    pub command: i32,
}

/// Script execution state mirroring `C_program`.
#[derive(Debug, Clone, Default)]
pub struct ProgramState {
    pub instructions: Vec<ScriptInstruction>,
    pub cur_command: usize,
    pub command_time: u32,
    pub pending_event: Option<i32>,
    pub done_called: bool,
}

impl ProgramState {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn next_command(&mut self) {
        self.cur_command = self.cur_command.saturating_add(1);
        self.command_time = 0;
    }

    pub fn set_event(&mut self, event: i32) {
        self.pending_event = Some(event);
    }

    pub fn done(&mut self) {
        self.cur_command = 0;
        self.command_time = 0;
        self.pending_event = None;
        self.done_called = true;
    }
}

/// Scriptable trigger/detector actor (`C_detector`, `ACTOR_DETECTOR`).
#[derive(Debug, Clone)]
pub struct Detector {
    pub actor: ActorBase,
    pub program: ProgramState,
    pub human_types: i32,
    pub signal: bool,
    pub wait_for_use: bool,
    pub wait_for_hit: bool,
    pub dyn_colls: bool,
    pub using_object_id: UsingObjectId,
    pub colls: Vec<CollId>,
    pub coll_matrices: Vec<Mat4>,
    pub coll_inv_matrices: Vec<Mat4>,
    pub num_colls: usize,
}

impl Detector {
    pub fn new(id: ActorId) -> Self {
        Self {
            actor: ActorBase::new(id, ACTOR_DETECTOR),
            program: ProgramState::new(),
            human_types: 0,
            signal: false,
            wait_for_use: false,
            wait_for_hit: false,
            dyn_colls: false,
            using_object_id: id,
            colls: Vec::new(),
            coll_matrices: Vec::new(),
            coll_inv_matrices: Vec::new(),
            num_colls: 0,
        }
    }

    /// Erases all dynamic collisions owned by this detector in reverse order (`C_detector::EraseColls`).
    pub fn erase_colls(&mut self, collision: &mut CollisionWorld) {
        while let Some(cid) = self.colls.pop() {
            collision.dyn_erase(cid);
        }
        self.coll_matrices.clear();
        self.coll_inv_matrices.clear();
        self.num_colls = 0;
    }

    /// Port of `C_detector::GameDone` (`Game.exe` VA `0x00432a80`, RVA `0x32a80`).
    pub fn game_done(
        &mut self,
        scene: &mut SceneWorld,
        collision: &mut CollisionWorld,
        game: &mut GameHooks,
    ) {
        game.del_using_object(self.using_object_id);
        self.actor.game_done(scene);
        self.program.done();
        self.erase_colls(collision);
    }

    /// Port of `C_detector::Hit` (`Game.exe` VA `0x00433020`, RVA `0x33020`).
    pub fn hit(&mut self, collision: &mut CollisionWorld) -> bool {
        if self.wait_for_hit {
            if let Some(ins) = self.program.instructions.get(self.program.cur_command) {
                if ins.command == CMD_DETECTOR_WAITFORHIT {
                    self.program.next_command();
                }
            }
            self.wait_for_hit = false;
            self.actor.set_act_state(ACTSTATE_ACTIVE);
            self.erase_colls(collision);
            return true;
        }
        if self.dyn_colls {
            self.program.set_event(EVENT_DETECTOR_HIT);
            return true;
        }
        false
    }

    /// Port of `C_detector::CreateColls` (`Game.exe` VA `0x004330b0`, RVA `0x330b0`).
    ///
    /// When `!dynamic`, searches descendant dummy frames whose property starts with `"DYNB"`.
    /// If any are found, creates one `DYNCOLL_OBB` (`DYNCOLLF_TRIGGER`) per matching dummy.
    /// Otherwise creates a single `DYNCOLL_OBB` (`DYNCOLLF_TRIGGER | DYNCOLLF_UPPER`) around
    /// the detector's own frame.
    pub fn create_colls(
        &mut self,
        dynamic: bool,
        scene: &SceneWorld,
        collision: &mut CollisionWorld,
    ) {
        self.erase_colls(collision);
        let Some(root_fid) = self.actor.frame else {
            return;
        };
        let Some(root_node) = scene.frames.get(root_fid) else {
            return;
        };

        if !dynamic {
            let matching_dummies: Vec<FrameId> = scene
                .collect_dummy_descendants(root_fid)
                .into_iter()
                .filter(|&fid| {
                    scene
                        .frames
                        .get(fid)
                        .and_then(|n| n.property.as_deref())
                        .is_some_and(|p| p.as_bytes().starts_with(b"DYNB"))
                })
                .take(MAX_DETECTOR_COLLS)
                .collect();

            if !matching_dummies.is_empty() {
                for dummy_fid in matching_dummies {
                    let Some(dummy) = scene.frames.get(dummy_fid) else {
                        continue;
                    };
                    let mut bbox = dummy.dummy_bbox;
                    let scale = dummy.world_scale.sanitize();
                    let raw_radius = bbox.max.sub(bbox.min).magnitude() * 0.5 * scale.y.abs();
                    let radius = if raw_radius.is_finite() && raw_radius >= 0.0 {
                        raw_radius
                    } else {
                        0.0
                    };
                    bbox.min = bbox.min.mul_components(scale);
                    bbox.max = bbox.max.mul_components(scale);

                    let mut m = dummy.world_rot.rotation_matrix();
                    m.set_translation(dummy.world_pos);
                    let inv_m = m.invert();

                    let mut obj = DynamicCollObject::new();
                    obj.coll_type = DYNCOLL_OBB;
                    obj.flags = DYNCOLLF_TRIGGER;
                    obj.bsphere = BSphere {
                        pos: dummy.world_pos.sanitize(),
                        radius,
                    };
                    obj.bbox = bbox;
                    obj.matrix = m;
                    obj.inv_matrix = inv_m;
                    obj.frame = Some(root_fid);
                    obj.owner = Some(self.actor.id);

                    let cid = collision.dyn_insert(obj);
                    self.colls.push(cid);
                    self.coll_matrices.push(m);
                    self.coll_inv_matrices.push(inv_m);
                    self.num_colls = self.num_colls.saturating_add(1);
                }
                return;
            }
        }

        let mut bbox = if root_node.frame_type == FrameType::Dummy {
            root_node.dummy_bbox
        } else {
            root_node.hr_bbox
        };
        let half = bbox.max.sub(bbox.min).scale(0.5);
        let scale = root_node.world_scale.sanitize();
        let raw_radius = half.magnitude() * scale.y.abs();
        let radius = if raw_radius.is_finite() && raw_radius >= 0.0 {
            raw_radius
        } else {
            0.0
        };
        let sphere_pos = half.add(bbox.min).transform_matrix(&root_node.matrix);

        bbox.min = bbox.min.mul_components(scale);
        bbox.max = bbox.max.mul_components(scale);

        let mut m = root_node.world_rot.rotation_matrix();
        m.set_translation(root_node.world_pos);
        let inv_m = m.invert();

        let mut obj = DynamicCollObject::new();
        obj.coll_type = DYNCOLL_OBB;
        obj.flags = DYNCOLLF_TRIGGER | DYNCOLLF_UPPER;
        obj.bsphere = BSphere {
            pos: sphere_pos,
            radius,
        };
        obj.bbox = bbox;
        obj.matrix = m;
        obj.inv_matrix = inv_m;
        obj.frame = Some(root_fid);
        obj.owner = Some(self.actor.id);

        let cid = collision.dyn_insert(obj);
        self.colls.push(cid);
        self.coll_matrices.push(m);
        self.coll_inv_matrices.push(inv_m);
        self.num_colls = self.num_colls.saturating_add(1);
    }
}

impl Default for Detector {
    fn default() -> Self {
        Self::new(0)
    }
}

// ============================================================================
// Unit Tests
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dropout_arena_lifecycle_eviction_and_removal() {
        let mut arena = DropOutArena::new();
        let mut game = GameHooks::new();

        // First DropOut allocates the 15-slot arena.
        let mut parts: Vec<DropOut> = (1..=16).map(|id| DropOut::new(id, &mut arena)).collect();
        assert!(arena.allocated);
        assert_eq!(arena.arena_size, DROPOUT_ARENA_SIZE);
        assert_eq!(arena.dropout_count, 16);

        // Fill all 15 slots via ACTSTATE_INACTIVE.
        for p in parts.iter_mut().take(15) {
            p.ph.actor.set_act_state(ACTSTATE_INACTIVE);
            assert_eq!(p.change_state(&mut arena, &mut game), None);
        }
        assert_eq!(arena.arena_last, 15);
        assert_eq!(arena.slots[0], Some(1));

        // 16th part evicts oldest (id=1).
        parts[15].ph.actor.set_act_state(ACTSTATE_INACTIVE);
        let evicted = parts[15].change_state(&mut arena, &mut game);
        assert_eq!(evicted, Some(1));
        assert_eq!(game.pending_state_changes, vec![(1, ACTSTATE_NONE)]);
        assert_eq!(arena.arena_last, 15);
        assert_eq!(arena.slots[0], Some(2));
        assert_eq!(arena.slots[14], Some(16));

        // Moving part (id=2) wakes to ACTSTATE_ACTIVE and leaves arena.
        parts[1].ph.actor.set_act_state(ACTSTATE_ACTIVE);
        parts[1].change_state(&mut arena, &mut game);
        assert_eq!(arena.arena_last, 14);
        assert_eq!(arena.slots[0], Some(3));

        // Part entering ACTSTATE_NONE leaves arena and notifies game invalidation/removal.
        parts[2].ph.actor.set_act_state(ACTSTATE_NONE);
        parts[2].change_state(&mut arena, &mut game);
        assert_eq!(arena.arena_last, 13);
        assert!(game.invalidated_actors.contains(&(3, false)));
        assert!(game.removed_temporary_actors.contains(&3));

        // Cutscene-recorded parts do not enter the arena.
        let mut recorded = DropOut::new(99, &mut arena);
        recorded.ph.actor.act_flags = ACTF_CUTSCENE_RECORDED;
        recorded.ph.actor.set_act_state(ACTSTATE_INACTIVE);
        recorded.change_state(&mut arena, &mut game);
        assert_eq!(arena.arena_last, 13);

        // Destroying all parts frees the arena on the last one; double-destroy is safe.
        recorded.destroy(&mut arena);
        recorded.destroy(&mut arena);
        for p in &mut parts {
            p.destroy(&mut arena);
        }
        assert_eq!(arena.dropout_count, 0);
        assert!(!arena.allocated);
        assert!(arena.slots.is_empty());
    }

    #[test]
    fn dropout_init_wheel_box_and_game_lifecycle() {
        let mut arena = DropOutArena::new();
        let mut scene = SceneWorld::new();
        let mut coll = CollisionWorld::new();
        let mut game = GameHooks::new();

        let fid = scene.add_frame(FrameNode::new("bumper", FrameType::Visual));
        let mut drop = DropOut::new(7, &mut arena);
        assert!(drop.ph.init(fid, &mut scene));
        drop.game_init(&mut scene, &mut coll);
        assert!(drop.ph.actor.not_saved);
        assert!(!drop.fading);

        let wheel = ThingWheel {
            radius: 0.4,
            width: 0.2,
            weight: 12.0,
            velocity: Vec3::new(0.0, 0.0, 0.0),
            friction: 0.6,
            rolling_friction: 0.02,
        };
        drop.init_wheel(&wheel);
        assert_eq!(drop.ph.thing_type, PHTHING_WHEEL);
        assert_eq!(drop.ph.actor.act_state, ACTSTATE_INACTIVE);

        let box_cfg = DropOutBox {
            weight: 4.0,
            velocity: Vec3::new(2.0, 1.0, 0.0),
            friction: 0.45,
            kind: DROPOUT_BUMPER,
        };
        drop.init_box(&box_cfg, &scene);
        assert_eq!(drop.ph.thing_type, PHTHING_BOX);
        assert_eq!(drop.kind, DROPOUT_BUMPER);

        drop.ph.actor.act_flags = ACTF_CUTSCENE_PLAYED;
        drop.game_done(&mut scene, &mut coll, &mut game);
        assert_eq!(game.rewound_cutscene_actors, vec![7]);
        assert_eq!(game.detached_cutscene_actors, vec![7]);
        assert_eq!(drop.ph.actor.frame, None);
        assert_eq!(scene.frames[fid].ref_count, 0);

        drop.destroy(&mut arena);
    }

    #[test]
    fn blood_drop_and_manager_gravity_and_impact_tracks() {
        let mut mgr = BloodManager::new();
        let mut coll = CollisionWorld::new();
        let mut game = GameHooks::new();
        let mut rng = DeterministicRng::new(42);

        mgr.game_init();
        mgr.add_blood(
            Vec3::new(0.0, 2.0, 0.0),
            Vec3::new(1.0, 0.0, 0.0),
            1.5,
            4,
            true,
        );
        // Second drop rises faster than 20 m/s -> culled immediately.
        mgr.add_blood(
            Vec3::new(0.0, 1.0, 0.0),
            Vec3::new(0.0, 25.0, 0.0),
            1.0,
            2,
            false,
        );
        assert_eq!(mgr.bloods.len(), 2);

        // First tick (100 ms): no collision yet, second drop removed, first falls.
        mgr.tick(100, &mut coll, &mut game, &mut rng);
        assert_eq!(mgr.bloods.len(), 1);
        assert!((mgr.bloods[0].dir.y - (-1.0)).abs() < 1e-5);
        assert!((mgr.bloods[0].pos.x - 0.1).abs() < 1e-5);

        // Next tick hits floor and spawns a track decal half a metre off the surface.
        coll.static_hit_override = Some(LineCollisionHit {
            hit_pos: Vec3::new(0.2, 0.0, 0.0),
            normal: Vec3::Y,
            flags: 0,
            material: 1,
            owner: None,
        });
        mgr.tick(100, &mut coll, &mut game, &mut rng);
        assert!(mgr.bloods.is_empty());
        assert_eq!(coll.last_test_flags, COLF2_SHOT_PASS_HALF | COLF2_SHOT_PASS);
        assert_eq!(game.track_effects.len(), 1);
        let eff = game.track_effects[0];
        assert!((eff.pos.y - 0.5).abs() < 1e-5);
        assert_eq!(eff.normal, Vec3::new(0.0, -1.0, 0.0));
        assert_eq!(eff.texture, 4);
        assert!(eff.grow);

        mgr.add_blood(Vec3::ZERO, Vec3::ZERO, 1.0, 0, false);
        mgr.game_done();
        assert!(mgr.bloods.is_empty());
        mgr.destroy();
    }

    #[test]
    fn bottle_lifecycle_impulse_hit_bounce_and_save_size() {
        let mut scene = SceneWorld::new();
        let mut coll = CollisionWorld::new();
        let mut rng = DeterministicRng::new(123);

        let fid = scene.add_frame(FrameNode::new("bottle01", FrameType::Visual));
        let mut bottle = Bottle::new(10);
        assert!(!bottle.init(None, &mut scene));
        assert!(bottle.init(Some(fid), &mut scene));
        assert!(scene.frames[fid].debustized);

        assert_eq!(
            bottle.save_game_get_size(&scene),
            ACTOR_SAVEGAME_SIZE + BOTTLE_SAVEGAME_SIZE
        );

        bottle.game_init(&mut scene, &mut coll, &mut rng);
        assert_eq!(bottle.actor.act_state, ACTSTATE_INACTIVE);
        assert!(bottle.coll_id.is_some());

        // Impulse wakes bottle and sets motion.
        bottle.absolute_impulse(Vec3::new(6.0, 0.0, 0.0));
        assert_eq!(bottle.actor.act_state, ACTSTATE_ACTIVE);
        assert!((bottle.speed - 6.0).abs() < 1e-5);

        // Free-flight step increases fall_speed and advances pos.
        bottle.ai(100, &mut coll);
        assert!((bottle.actor.pos.x - 0.6).abs() < 1e-4);
        assert!((bottle.fall_speed - 1.0).abs() < 1e-4);

        // Floor bounce reflects velocity and scales speed by bounce (0.4).
        coll.line_v_hit_override = Some(LineCollisionHit {
            hit_pos: Vec3::new(1.0, 0.0, 0.0),
            normal: Vec3::Y,
            flags: COLLHF_DYNAMIC,
            material: 7,
            owner: Some(42),
        });
        bottle.ai(100, &mut coll);
        assert_eq!(bottle.bounces, 1);
        assert_eq!(bottle.hit_material, 7);
        assert_eq!(bottle.hit_actor, Some(42));
        assert!(bottle.hit);
        assert!(bottle.move_dir.y > 0.0);

        // Update propagates pos to frame and dynamic collision sphere.
        bottle.update(100, &mut scene, &mut coll);
        assert_eq!(scene.frames[fid].pos, bottle.actor.pos);
        assert_eq!(scene.frames[fid].sector_updates, 1);

        // Shot hit mutates v1 in place (abs y, * 15) and activates bottle.
        let mut hit_dir = Vec3::new(1.0, -2.0, 0.0);
        assert!(bottle.hit(HIT_SHOT, &mut hit_dir, &mut rng));
        assert!((hit_dir.x - 15.0).abs() < 1e-4);
        assert!((hit_dir.y - 30.0).abs() < 1e-4);
        assert_eq!(bottle.actor.act_state, ACTSTATE_ACTIVE);

        // Fast fall > 50 stops the bottle into ACTSTATE_NONE.
        bottle.fall_speed = 60.0;
        bottle.ai(16, &mut coll);
        assert_eq!(bottle.actor.act_state, ACTSTATE_NONE);

        bottle.game_done(&mut scene, &mut coll);
        assert!(bottle.coll_id.is_none());
        bottle.destroy();
    }

    #[test]
    fn box_new_and_cartridge_behaviors() {
        let mut scene = SceneWorld::new();
        let mut coll = CollisionWorld::new();

        let mut b = BoxNew::new(20);
        let fid = scene.add_frame(FrameNode::new("crate", FrameType::Visual));
        assert!(b.ph.init(fid, &mut scene));
        b.ph.game_init(&mut scene, &mut coll);
        let cid = b.ph.coll_id.expect("box coll");
        assert!(coll.objects[cid].inserted);
        b.destroy(&mut coll);
        assert!(!coll.objects[cid].inserted);

        // Cartridge leaves frame where it lies on GameDone.
        let cfid = scene.add_frame(FrameNode::new("shell", FrameType::Visual));
        let mut cart = Cartridge::new(21);
        assert!(!cart.bottle.use_coll);
        assert_eq!(cart.bottle.actor.actor_type, ACTOR_CARTRIDGE);
        assert!(cart.bottle.init(Some(cfid), &mut scene));
        cart.set_shotgun_shell(true);
        assert!(cart.shotgun_shell);
        assert!((cart.bottle.bounce - 0.2).abs() < 1e-6);

        let final_pos = Vec3::new(3.0, 0.05, -2.0);
        scene.frames[cfid].pos = final_pos;
        cart.game_done(&mut scene, &mut coll);
        assert_eq!(scene.frames[cfid].pos, final_pos);

        assert!(cart.scalar_deleting_destroy(1));
        assert!(cart.destroyed);
        assert!(!cart.scalar_deleting_destroy(0));
    }

    #[test]
    fn crash_obj_property_parsing_create_actor_colls_off_and_outermost() {
        let mut scene = SceneWorld::new();
        let mut coll = CollisionWorld::new();
        let mut game = GameHooks::new();

        // Build a model with a child visual frame carrying rich property flags.
        let model_fid = scene.add_frame(FrameNode::new("lamp_c1", FrameType::Model));
        let mut piece = FrameNode::new("piece0", FrameType::Visual);
        piece.world_pos = Vec3::new(10.0, 2.0, 0.0);
        piece.property = Some("ignored;gdfse+hzx25m5n9l3i11v4t1;tail".to_owned());
        let piece_fid = scene.add_frame(piece);
        scene.link_frame(piece_fid, Some(model_fid), 0);

        // Attach a collision to piece_fid and verify CollsOff disables it recursively.
        let mut cobj = DynamicCollObject::new();
        cobj.frame = Some(piece_fid);
        let cid = coll.dyn_insert(cobj);
        model_collisions_off_colls_off(model_fid, &scene, &mut coll);
        assert_ne!(coll.objects[cid].flags & COLLHF_DISABLED, 0);

        // CreateCrashActors::S_hlp::CreateActor detaches piece and creates CrashObj.
        let mut next_id: ActorId = 100;
        let mut objs = Vec::new();
        let args = CreateCrashActorArgs {
            model: model_fid,
            root: Some(piece_fid),
            name: "lamp_c",
            number: 1,
            power: 40.0,
            physics: true,
        };
        create_crash_actors_create_actor(
            model_fid,
            Vec3::new(1.0, 0.0, 0.0),
            false,
            &args,
            &mut next_id,
            &mut scene,
            &mut game,
            &mut objs,
        );
        assert_eq!(objs.len(), 1);
        let obj = &objs[0];
        assert_eq!(
            obj.flags,
            CRASHF_GLASS
                | CRASHF_DEBRIS
                | CRASHF_FIRE
                | CRASHF_SPARKS
                | CRASHF_EXPLODE
                | CRASHF_MODEL
                | CRASHF_HEALTH
                | CRASHF_PARTICLE
        );
        assert!(!obj.has_physics); // Z cleared physics
        assert!((obj.health - 23.0).abs() < 1e-5); // 25.0 - 2.0
        assert!((obj.piece_weight - 5.0).abs() < 1e-5);
        assert_eq!(obj.material_id, 9);
        assert_eq!(obj.particle, 3);
        assert_eq!(obj.ph.hit_sound, 11);
        assert_eq!(obj.ph.material, 4);
        assert!(obj.ph.hit_sound_restart);
        assert_eq!(obj.model_name.as_deref(), Some("lamp_c"));
        assert_eq!(obj.crash_number, 1);
        assert_eq!(game.hydrants, vec![piece_fid]);
        assert!(scene.frames[piece_fid].property.is_none());

        // Add a second crash object further from the camera and verify DestroyOuterMostCrashObject.
        let mut far_frame = FrameNode::new("far_piece", FrameType::Visual);
        far_frame.world_pos = Vec3::new(50.0, 0.0, 0.0);
        let far_fid = scene.add_frame(far_frame);
        let mut far_obj = CrashObj::new(101);
        assert!(far_obj.init(far_fid, &mut scene, &mut game));
        far_obj.set_model_file_name(Some("should_not_store_without_flag"));
        assert!(far_obj.model_name.is_none());
        objs.push(far_obj);

        let mut crash_count = objs.len();
        let chosen =
            CrashObj::destroy_outer_most_crash_object(crash_count, Vec3::ZERO, &mut objs, &scene);
        assert_eq!(chosen, Some(1));
        assert_ne!(objs[1].flags & CRASHF_DESTROY, 0);

        objs[0].game_done(&mut scene, &mut coll, &mut crash_count);
        assert_eq!(crash_count, 1);
        assert!(objs[0].model_name.is_none());
        assert!(objs[0].scalar_deleting_destroy(1));
    }

    #[test]
    fn detector_create_colls_hit_and_game_done() {
        let mut scene = SceneWorld::new();
        let mut coll = CollisionWorld::new();
        let mut game = GameHooks::new();

        let root_fid = scene.add_frame(FrameNode::new("det_root", FrameType::Visual));
        let mut d1 = FrameNode::new("box1", FrameType::Dummy);
        d1.property = Some("DYNB_trigger".to_owned());
        d1.world_pos = Vec3::new(1.0, 2.0, 3.0);
        d1.world_scale = Vec3::new(2.0, 2.0, 2.0);
        let d1_fid = scene.add_frame(d1);
        scene.link_frame(d1_fid, Some(root_fid), 0);

        let mut d2 = FrameNode::new("ignored_dummy", FrameType::Dummy);
        d2.property = Some("OTHER".to_owned());
        let d2_fid = scene.add_frame(d2);
        scene.link_frame(d2_fid, Some(root_fid), 0);

        let mut det = Detector::new(300);
        assert!(det.actor.init(root_fid, &mut scene));

        // Non-dynamic with DYNB dummy creates 1 DYNCOLLF_TRIGGER collision at dummy.
        det.create_colls(false, &scene, &mut coll);
        assert_eq!(det.num_colls, 1);
        let c0 = &coll.objects[det.colls[0]];
        assert_eq!(c0.coll_type, DYNCOLL_OBB);
        assert_eq!(c0.flags, DYNCOLLF_TRIGGER);
        assert_eq!(c0.bsphere.pos, Vec3::new(1.0, 2.0, 3.0));
        assert_eq!(c0.frame, Some(root_fid));
        assert_eq!(c0.owner, Some(300));

        // Hit while wait_for_hit advances CMD_DETECTOR_WAITFORHIT and erases colls.
        det.program.instructions = vec![ScriptInstruction {
            command: CMD_DETECTOR_WAITFORHIT,
        }];
        det.wait_for_hit = true;
        det.actor.set_act_state(ACTSTATE_INACTIVE);
        assert!(det.hit(&mut coll));
        assert!(!det.wait_for_hit);
        assert_eq!(det.program.cur_command, 1);
        assert_eq!(det.actor.act_state, ACTSTATE_ACTIVE);
        assert_eq!(det.num_colls, 0);

        // Dynamic mode bypasses DYNB dummies and builds 1 DYNCOLLF_TRIGGER | DYNCOLLF_UPPER coll.
        det.dyn_colls = true;
        det.create_colls(true, &scene, &mut coll);
        assert_eq!(det.num_colls, 1);
        assert_eq!(
            coll.objects[det.colls[0]].flags,
            DYNCOLLF_TRIGGER | DYNCOLLF_UPPER
        );

        // Hit while dyn_colls fires EVENT_DETECTOR_HIT.
        assert!(det.hit(&mut coll));
        assert_eq!(det.program.pending_event, Some(EVENT_DETECTOR_HIT));

        // GameDone deletes using object, resets program, and erases colls.
        det.game_done(&mut scene, &mut coll, &mut game);
        assert_eq!(game.removed_using_objects, vec![300]);
        assert!(det.program.done_called);
        assert_eq!(det.num_colls, 0);
    }

    #[test]
    fn non_finite_inputs_and_utf8_properties_are_handled_safely() {
        let mut scene = SceneWorld::new();
        let mut coll = CollisionWorld::new();
        let mut game = GameHooks::new();
        let mut rng = DeterministicRng::new(7);

        let mut drop = BloodDrop::new();
        drop.init(
            Vec3::new(f32::NAN, 1.0, 0.0),
            Vec3::new(0.0, f32::INFINITY, 0.0),
            f32::NAN,
            1,
            false,
        );
        assert_eq!(drop.pos, Vec3::ZERO);
        assert!(!drop.tick(f32::NAN, &mut coll, &mut game, &mut rng));
        assert!(!drop.tick(-1.0, &mut coll, &mut game, &mut rng));

        let mut bottle = Bottle::new(50);
        bottle.speed = f32::NAN;
        bottle.ai(16, &mut coll);
        assert_eq!(bottle.actor.act_state, ACTSTATE_NONE);

        // Non-ASCII UTF-8 property before and after semicolons must never panic.
        let mut node = FrameNode::new("utf8_obj", FrameType::Visual);
        node.property =
            Some("pr\u{00e9}fix;g\u{00fc}x999999999999999999999m0;s\u{00fc}ffix".to_owned());
        let fid = scene.add_frame(node);
        let mut obj = CrashObj::new(51);
        assert!(obj.init(fid, &mut scene, &mut game));
        assert_ne!(obj.flags & CRASHF_GLASS, 0);
        assert_ne!(obj.flags & CRASHF_HEALTH, 0);
        assert!(obj.health.is_finite());
        assert_eq!(obj.piece_weight, 0.0);
    }

    #[test]
    fn scene_world_rejects_ancestor_cycles_and_traversals_deduplicate_visited() {
        let mut scene = SceneWorld::new();
        let mut coll = CollisionWorld::new();
        let mut game = GameHooks::new();

        let a = scene.add_frame(FrameNode::new("a", FrameType::Model));
        let b = scene.add_frame(FrameNode::new("b", FrameType::Dummy));
        let c = scene.add_frame(FrameNode::new("c", FrameType::Visual));
        let t = scene.add_frame(FrameNode::new("targetE", FrameType::Target));

        scene.link_frame(b, Some(a), 0);
        scene.link_frame(c, Some(b), 0);
        scene.link_frame(t, Some(c), 0);

        // Attempting to link ancestor `a` under descendant `c` must be rejected without mutating `a`.
        scene.link_frame(a, Some(c), 1);
        assert_eq!(scene.frames[a].parent, None);
        assert!(!scene.frames[c].children.contains(&a));

        // Even if someone manually injects a cycle into `children`, all traversals visit each frame once.
        scene.frames[c].children.push(a);
        scene.disable_target_children(a);
        assert!(!scene.frames[t].on);

        let dummies = scene.collect_dummy_descendants(a);
        assert_eq!(dummies, vec![b]);

        let mut cobj = DynamicCollObject::new();
        cobj.frame = Some(c);
        let cid = coll.dyn_insert(cobj);
        model_collisions_off_colls_off(a, &scene, &mut coll);
        assert_ne!(coll.objects[cid].flags & COLLHF_DISABLED, 0);

        let mut next_id: ActorId = 500;
        let mut objs = Vec::new();
        let args = CreateCrashActorArgs {
            model: a,
            root: Some(a),
            name: "cyc",
            number: 1,
            power: 10.0,
            physics: true,
        };
        create_crash_actors_create_actor(
            a,
            Vec3::new(1.0, 0.0, 0.0),
            false,
            &args,
            &mut next_id,
            &mut scene,
            &mut game,
            &mut objs,
        );
        assert_eq!(objs.len(), 1);
    }

    #[test]
    fn phthing_finiteness_and_detector_non_negative_bsphere_radius() {
        let mut scene = SceneWorld::new();
        let mut coll = CollisionWorld::new();

        // Non-finite hr_bbox and huge weight/gravity must keep PhThingBase fields finite.
        let mut node = FrameNode::new("weird_box", FrameType::Visual);
        node.hr_bbox = BBox {
            min: Vec3::new(f32::NAN, -1e38, 0.0),
            max: Vec3::new(1e38, 1e38, 10.0),
        };
        let fid = scene.add_frame(node);

        let mut ph = PhThingBase::new(1, ACTOR_BOX_NEW);
        assert!(ph.init(fid, &mut scene));
        ph.gravity = f32::INFINITY;
        ph.init_box(
            &ThingBox {
                weight: f32::MAX,
                velocity: Vec3::new(f32::NAN, 0.0, 0.0),
                friction: f32::INFINITY,
            },
            &scene,
        );
        assert!(ph.center_offset.is_finite());
        assert!(ph.inv_inertia.is_finite());
        assert!(ph.gravity_force.is_finite());

        ph.init_wheel(&ThingWheel {
            radius: 1e20,
            width: 1.0,
            weight: f32::MAX,
            velocity: Vec3::ZERO,
            friction: 0.5,
            rolling_friction: 0.01,
        });
        assert!(ph.inv_inertia.is_finite());
        assert!(ph.gravity_force.is_finite());
        assert!(ph.stiffness.is_finite());

        // Negative world_scale.y on both DYNB dummy and root frame must yield non-negative BSphere.radius.
        let mut root = FrameNode::new("neg_det", FrameType::Visual);
        root.world_scale = Vec3::new(1.0, -3.0, 1.0);
        let root_fid = scene.add_frame(root);
        let mut dummy = FrameNode::new("neg_dummy", FrameType::Dummy);
        dummy.property = Some("DYNB_neg".to_owned());
        dummy.world_scale = Vec3::new(2.0, -2.5, 2.0);
        let dummy_fid = scene.add_frame(dummy);
        scene.link_frame(dummy_fid, Some(root_fid), 0);

        let mut det = Detector::new(400);
        assert!(det.actor.init(root_fid, &mut scene));
        det.create_colls(false, &scene, &mut coll);
        assert_eq!(det.num_colls, 1);
        assert!(coll.objects[det.colls[0]].bsphere.radius > 0.0);

        det.create_colls(true, &scene, &mut coll);
        assert_eq!(det.num_colls, 1);
        assert!(coll.objects[det.colls[0]].bsphere.radius > 0.0);
    }
}
