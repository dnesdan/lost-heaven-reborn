#![forbid(unsafe_code)]
//! Remaining Game.exe Final Tail Non-STL Helpers (Game.exe) - ported from mafia-re.
//!
//! Covers the final 43 non-STL functions from `Game.exe`:
//! - `game/tools.cpp`: `C_compass`, `C_silver_screen`, `C_fire`, `C_sound_table`, `soundArena`
//! - `ls3df/I3D/I3d_math.h`: `S_vector2`, `S_vector`, `S_matrix`, `S_quat`
//! - `ls3df/I3D/...`: `I3D_scene`, `I3D_animation_set`, `I3D_camera`, `I3D_dummy`,
//!   `I3D_model`, `I3D_sound`, `I3D_face_group`, `I3D_mesh_level`, `I3D_mesh_object`,
//!   `I3D_lit_object`, `I3D_object`, `I3D_visual`

use std::collections::BTreeMap;

/// Engine marginal-zero threshold (`MRG_ZERO` in `ls3df/ls3df.h`).
pub const MRG_ZERO: f32 = 1e-8_f32;

/// Fire particle identifier (`PARTICLE_FIRE` in `game/tools.h`).
pub const PARTICLE_FIRE: i32 = 21;
/// Fire burning sound table id (`SOUND_FIRE_BURNING` in `game/tools.h`).
pub const SOUND_FIRE_BURNING: u32 = 20;
/// Minimum duration (ms) for a fire to play a burning sound, and fade-out window (`FIRE_SOUND_TIME`).
pub const FIRE_SOUND_TIME: i32 = 2000;
/// Fire hit type (`HIT_FIRE` in `game/actors/C_actor.h`).
pub const HIT_FIRE: u32 = 3;

/// Number of sound slots in `soundArena` (`NUM_ARENA_SOUNDS`).
pub const NUM_ARENA_SOUNDS: usize = 16;
/// Lifetime / pruning interval (ms) for arena sounds (`ARENA_SOUND_TIME`).
pub const ARENA_SOUND_TIME: u32 = 2000;

/// Maximum files per sound table entry (`SOUND_TABLE_FILES`).
pub const SOUND_TABLE_FILES: usize = 6;
/// Maximum parameter sets per sound table entry (`SOUND_TABLE_PARAMS`).
pub const SOUND_TABLE_PARAMS: usize = 4;

/// Sound parameter types (`SOUNDPARAM_*` in `game/tools.h`).
pub const SOUNDPARAM_AMBIENT: u8 = 0;
pub const SOUNDPARAM_POINT: u8 = 1;
pub const SOUNDPARAM_SPOT: u8 = 2;
pub const SOUNDPARAM_VOLUME: u8 = 3;

/// Maximum LODs per mesh object (`I3D_MAX_LODS` in `ls3df/I3D/mesh/I3d_mesh.h`).
pub const I3D_MAX_LODS: usize = 10;
/// Maximum lighting levels per lit object (`I3D_MAX_LIT_LEVELS` in `ls3df/I3D/visuals/I3d_lit_object.h`).
pub const I3D_MAX_LIT_LEVELS: usize = 6;

/// Opaque frame identifier.
pub type FrameId = u32;
/// Opaque camera identifier.
pub type CameraId = u32;
/// Opaque sector identifier.
pub type SectorId = u32;
/// Opaque sound identifier.
pub type SoundId = u32;
/// Opaque actor identifier.
pub type ActorId = u32;
/// Opaque material identifier.
pub type MaterialId = u32;
/// Opaque mesh object identifier.
pub type MeshObjectId = u32;
/// Opaque lit LOD identifier.
pub type LitLodId = u32;

/// Result codes mirroring `LS3D_RESULT` in `ls3df/ls3df.h`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u32)]
pub enum Ls3dResult {
    Ok = 0,
    ObjectNotFound = 0x8000_0006,
    InvalidParams = 0x8000_0007,
}

/// Visual four-character type codes mirroring `I3D_VISUAL_TYPE` in `ls3df/I3D/I3d_common.h`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u32)]
pub enum I3dVisualType {
    Object = 0x5f4a_424f,
    LitObject = 0x5041_4d4c,
    Billboard = 0x4452_4242,
    SingleMesh = 0x4d47_4e53,
    LensFlare = 0x534e_454c,
    Morph = 0x4850_524d,
    SingleMorph = 0x524d_4d53,
    Projector = 0x4a4f_5250,
    PartBase = 0x4254_5250,
    PartElement = 0x4554_5250,
    LandPatch = 0x5044_4e4c,
    Mirror = 0x5252_494d,
    Shadow = 0x0044_4853,
}

// ============================================================================
// Math types (`ls3df/I3D/I3d_math.h`)
// ============================================================================

/// 2D floating-point vector (`S_vector2`).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct SVector2 {
    pub x: f32,
    pub y: f32,
}

impl SVector2 {
    pub const ZERO: Self = Self { x: 0.0, y: 0.0 };

    pub const fn new(x: f32, y: f32) -> Self {
        Self { x, y }
    }

    pub fn is_finite(&self) -> bool {
        self.x.is_finite() && self.y.is_finite()
    }

    /// `S_vector2::Dot` (`Game.exe` RVA `0x32f0`).
    pub fn dot(&self, v: &SVector2) -> f32 {
        self.x * v.x + self.y * v.y
    }

    /// `S_vector2::Square` (`Game.exe` RVA `0x11ac60`).
    pub fn square(&self) -> f32 {
        self.x * self.x + self.y * self.y
    }
}

/// 3D floating-point vector (`S_vector`).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct SVector {
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

impl SVector {
    pub const ZERO: Self = Self {
        x: 0.0,
        y: 0.0,
        z: 0.0,
    };

    pub const fn new(x: f32, y: f32, z: f32) -> Self {
        Self { x, y, z }
    }

    pub fn is_finite(&self) -> bool {
        self.x.is_finite() && self.y.is_finite() && self.z.is_finite()
    }

    pub fn sanitize(&self) -> Self {
        Self {
            x: if self.x.is_finite() { self.x } else { 0.0 },
            y: if self.y.is_finite() { self.y } else { 0.0 },
            z: if self.z.is_finite() { self.z } else { 0.0 },
        }
    }

    /// `S_vector::Zero` (`Game.exe` RVA `0x11ad20`).
    pub fn zero(&mut self) {
        self.x = 0.0;
        self.y = 0.0;
        self.z = 0.0;
    }

    /// `S_vector::operator-(void)` (`Game.exe` RVA `0x5d1f0`).
    pub fn negate(&self) -> SVector {
        SVector {
            x: -self.x,
            y: -self.y,
            z: -self.z,
        }
    }

    /// `S_vector::operator-=` (`Game.exe` RVA `0x564a0`).
    pub fn sub_assign_vec(&mut self, v: &SVector) -> &mut Self {
        self.x -= v.x;
        self.y -= v.y;
        self.z -= v.z;
        self
    }

    /// `S_vector::operator*=(float const &)` (`Game.exe` RVA `0xb9e0`).
    pub fn mul_assign_scalar(&mut self, f: f32) -> &mut Self {
        self.x *= f;
        self.y *= f;
        self.z *= f;
        self
    }

    /// `S_vector::operator*=(struct S_vector const &)` (`Game.exe` RVA `0x5ed00`).
    pub fn mul_assign_vec(&mut self, v: &SVector) -> &mut Self {
        self.x *= v.x;
        self.y *= v.y;
        self.z *= v.z;
        self
    }

    /// `S_vector::operator/=` (`Game.exe` RVA `0xf9bb0`).
    ///
    /// Computes the reciprocal once and multiplies each component, matching `I3d_math.h`.
    /// Guards against zero and non-finite divisors by leaving the vector unchanged.
    pub fn div_assign_scalar(&mut self, f: f32) -> &mut Self {
        if !f.is_finite() || f == 0.0 {
            return self;
        }
        let inv = 1.0_f32 / f;
        if !inv.is_finite() {
            return self;
        }
        self.x *= inv;
        self.y *= inv;
        self.z *= inv;
        self
    }

    /// `S_vector::operator/` (`Game.exe` RVA `0x1ca370`).
    ///
    /// Computes the reciprocal once and multiplies each component, matching `I3d_math.h`.
    /// Guards against zero and non-finite divisors by returning `SVector::ZERO`.
    pub fn div_scalar(&self, f: f32) -> SVector {
        if !f.is_finite() || f == 0.0 {
            return SVector::ZERO;
        }
        let inv = 1.0_f32 / f;
        if !inv.is_finite() {
            return SVector::ZERO;
        }
        SVector {
            x: self.x * inv,
            y: self.y * inv,
            z: self.z * inv,
        }
    }

    pub fn add(&self, v: &SVector) -> SVector {
        SVector {
            x: self.x + v.x,
            y: self.y + v.y,
            z: self.z + v.z,
        }
    }

    pub fn sub(&self, v: &SVector) -> SVector {
        SVector {
            x: self.x - v.x,
            y: self.y - v.y,
            z: self.z - v.z,
        }
    }

    pub fn mul_scalar(&self, f: f32) -> SVector {
        SVector {
            x: self.x * f,
            y: self.y * f,
            z: self.z * f,
        }
    }

    pub fn dot(&self, v: &SVector) -> f32 {
        self.x * v.x + self.y * v.y + self.z * v.z
    }

    pub fn cross(&self, v: &SVector) -> SVector {
        SVector {
            x: self.y * v.z - self.z * v.y,
            y: self.z * v.x - self.x * v.z,
            z: self.x * v.y - self.y * v.x,
        }
    }

    pub fn square(&self) -> f32 {
        self.x * self.x + self.y * self.y + self.z * self.z
    }

    pub fn magnitude(&self) -> f32 {
        let sq = self.square();
        if !sq.is_finite() || sq < MRG_ZERO {
            return 0.0;
        }
        if (sq - 1.0_f32).abs() < MRG_ZERO {
            return 1.0;
        }
        sq.sqrt()
    }

    /// Affine row-vector transform `v * m` matching `S_vector::operator*(const S_matrix &)`.
    pub fn mul_matrix(&self, m: &SMatrix) -> SVector {
        SVector {
            x: self.x * m.m[0][0] + self.y * m.m[1][0] + self.z * m.m[2][0] + m.m[3][0],
            y: self.x * m.m[0][1] + self.y * m.m[1][1] + self.z * m.m[2][1] + m.m[3][1],
            z: self.x * m.m[0][2] + self.y * m.m[1][2] + self.z * m.m[2][2] + m.m[3][2],
        }
    }
}

/// 4x4 row-major affine matrix (`S_matrix`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SMatrix {
    pub m: [[f32; 4]; 4],
}

impl Default for SMatrix {
    fn default() -> Self {
        Self::identity()
    }
}

impl SMatrix {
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

    pub fn is_finite(&self) -> bool {
        self.m.iter().all(|row| row.iter().all(|v| v.is_finite()))
    }

    /// `S_matrix::operator()` (`Game.exe` RVA `0x7a3b0`), bounds-checked.
    pub fn elem_mut(&mut self, r: usize, c: usize) -> Option<&mut f32> {
        self.m.get_mut(r).and_then(|row| row.get_mut(c))
    }

    /// Immutable element accessor complementing `elem_mut`.
    pub fn elem(&self, r: usize, c: usize) -> Option<f32> {
        self.m.get(r).and_then(|row| row.get(c)).copied()
    }

    /// `S_matrix::Zero` (`Game.exe` RVA `0x7a3d0`).
    pub fn zero(&mut self) {
        for row in &mut self.m {
            for cell in row.iter_mut() {
                *cell = 0.0;
            }
        }
    }

    /// Affine 4x4 matrix inverse helper matching `S_matrix::Inverse` (`ls3df/I3D/I3d_math.cpp`).
    ///
    /// Sets `self` to identity and returns `false` if `mat` is singular or contains non-finite values.
    pub fn inverse_from(&mut self, mat: &SMatrix) -> bool {
        if !mat.is_finite() {
            *self = Self::identity();
            return false;
        }
        let c00 = mat.m[1][1] * mat.m[2][2] - mat.m[2][1] * mat.m[1][2];
        let c10 = mat.m[2][2] * mat.m[1][0] - mat.m[2][0] * mat.m[1][2];
        let c20 = mat.m[2][1] * mat.m[1][0] - mat.m[1][1] * mat.m[2][0];
        let det = mat.m[0][0] * c00 - c10 * mat.m[0][1] + c20 * mat.m[0][2];
        if !det.is_finite() || det.abs() < MRG_ZERO {
            *self = Self::identity();
            return false;
        }
        let inv_det = 1.0_f32 / det;
        if !inv_det.is_finite() {
            *self = Self::identity();
            return false;
        }

        self.m[0][0] = inv_det * c00;
        self.m[0][1] = -(mat.m[2][2] * mat.m[0][1] - mat.m[2][1] * mat.m[0][2]) * inv_det;
        self.m[0][2] = (mat.m[1][2] * mat.m[0][1] - mat.m[0][2] * mat.m[1][1]) * inv_det;
        self.m[0][3] = 0.0;

        self.m[1][0] = -inv_det * c10;
        self.m[1][1] = (mat.m[0][0] * mat.m[2][2] - mat.m[0][2] * mat.m[2][0]) * inv_det;
        self.m[1][2] = -(mat.m[0][0] * mat.m[1][2] - mat.m[0][2] * mat.m[1][0]) * inv_det;
        self.m[1][3] = 0.0;

        self.m[2][0] = inv_det * c20;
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

        if !self.is_finite() {
            *self = Self::identity();
            return false;
        }
        true
    }

    /// `S_matrix::Invert` (`Game.exe` RVA `0x7a440`).
    ///
    /// Inverts `self` in place via `inverse_from(&copy)`.
    pub fn invert(&mut self) -> bool {
        let copy = *self;
        self.inverse_from(&copy)
    }
}

/// Quaternion with scalar `s` and vector part `v` (`S_quat`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SQuat {
    pub s: f32,
    pub v: SVector,
}

impl Default for SQuat {
    fn default() -> Self {
        Self::identity()
    }
}

impl SQuat {
    pub const fn identity() -> Self {
        Self {
            s: 1.0,
            v: SVector::ZERO,
        }
    }

    pub const fn new(s: f32, x: f32, y: f32, z: f32) -> Self {
        Self {
            s,
            v: SVector::new(x, y, z),
        }
    }

    /// `S_quat::operator+` (`Game.exe` RVA `0x7a4b0`).
    pub fn add(&self, q: &SQuat) -> SQuat {
        SQuat {
            s: self.s + q.s,
            v: self.v.add(&q.v),
        }
    }

    /// `S_quat::operator-` (`Game.exe` RVA `0x7a500`).
    ///
    /// Faithfully reproduces `Game.exe` (`I3d_math.h`): subtracts `s`, adds `v`.
    pub fn sub(&self, q: &SQuat) -> SQuat {
        SQuat {
            s: self.s - q.s,
            v: self.v.add(&q.v),
        }
    }

    /// `S_quat::operator*=` (`Game.exe` RVA `0x7a550`).
    pub fn mul_assign(&mut self, q: &SQuat) -> &mut Self {
        let s1 = self.s;
        self.s = self.s * q.s - self.v.dot(&q.v);
        self.v =
            q.v.mul_scalar(s1)
                .add(&self.v.mul_scalar(q.s))
                .add(&self.v.cross(&q.v));
        self
    }

    /// `S_quat::operator*(float)` (`Game.exe` RVA `0x7a640`).
    pub fn mul_scalar(&self, f: f32) -> SQuat {
        SQuat {
            s: self.s * f,
            v: self.v.mul_scalar(f),
        }
    }

    /// `S_quat::Dot` (`Game.exe` RVA `0x7a690`).
    pub fn dot(&self, q: SQuat) -> f32 {
        self.v.dot(&q.v) + self.s * q.s
    }
}

/// Axis-aligned bounding box (`I3D_bbox`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct I3dBbox {
    pub min: SVector,
    pub max: SVector,
}

impl Default for I3dBbox {
    fn default() -> Self {
        Self::invalid()
    }
}

impl I3dBbox {
    pub const fn new(min: SVector, max: SVector) -> Self {
        Self { min, max }
    }

    pub const fn invalid() -> Self {
        Self {
            min: SVector::new(1e16_f32, 1e16_f32, 1e16_f32),
            max: SVector::new(-1e16_f32, -1e16_f32, -1e16_f32),
        }
    }

    pub fn is_finite(&self) -> bool {
        self.min.is_finite() && self.max.is_finite()
    }

    pub fn is_valid(&self) -> bool {
        self.is_finite() && self.min.x <= self.max.x
    }

    pub fn contains(&self, p: &SVector) -> bool {
        self.is_valid()
            && p.is_finite()
            && p.x >= self.min.x
            && p.x <= self.max.x
            && p.y >= self.min.y
            && p.y <= self.max.y
            && p.z >= self.min.z
            && p.z <= self.max.z
    }
}

// ============================================================================
// I3D scene / animation / frame / mesh / visual accessors
// ============================================================================

/// Minimal frame descriptor for scene sector assignment.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct I3dFrameRef {
    pub id: FrameId,
    pub world_pos: SVector,
}

/// Registered sector volume in `I3dScene`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct I3dSectorVolume {
    pub id: SectorId,
    pub bounds: I3dBbox,
}

/// Scene state carrying active camera, primary sector, and frame-to-sector assignments (`I3D_scene`).
#[derive(Debug, Clone, Default)]
pub struct I3dScene {
    pub current_camera: Option<CameraId>,
    pub primary_sector: Option<SectorId>,
    pub sectors: Vec<I3dSectorVolume>,
    pub frame_sectors: BTreeMap<FrameId, SectorId>,
}

impl I3dScene {
    pub fn new(primary_sector: Option<SectorId>) -> Self {
        Self {
            current_camera: None,
            primary_sector,
            sectors: Vec::new(),
            frame_sectors: BTreeMap::new(),
        }
    }

    /// `I3D_scene::GetActiveCamera` (`Game.exe` RVA `0x7add0`).
    pub fn get_active_camera(&self) -> Option<CameraId> {
        self.current_camera
    }

    /// `I3D_scene::GetPrimarySector` (`Game.exe` RVA `0x7ade0`).
    pub fn get_primary_sector(&self) -> Option<SectorId> {
        self.primary_sector
    }

    /// Resolves and assigns a frame's sector from an explicit world position (`SetFrameSectorPos`).
    pub fn set_frame_sector_pos(&mut self, frame_id: FrameId, pos: SVector) -> Ls3dResult {
        if !pos.is_finite() {
            return Ls3dResult::InvalidParams;
        }
        // Check registered sectors in reverse order (matching I3D_scene::GetSector returning the last match),
        // falling back to primary_sector.
        let chosen = self
            .sectors
            .iter()
            .rev()
            .find(|s| s.bounds.contains(&pos))
            .map(|s| s.id)
            .or(self.primary_sector);

        match chosen {
            Some(sector_id) => {
                self.frame_sectors.insert(frame_id, sector_id);
                Ls3dResult::Ok
            }
            None => Ls3dResult::ObjectNotFound,
        }
    }

    /// `I3D_scene::SetFrameSector` (`Game.exe` RVA `0x7adf0`).
    ///
    /// Delegates to `set_frame_sector_pos(frame.id, frame.world_pos)`.
    pub fn set_frame_sector(&mut self, frame: &I3dFrameRef) -> Ls3dResult {
        self.set_frame_sector_pos(frame.id, frame.world_pos)
    }
}

/// Animation set (`I3D_animation_set` in `ls3df/I3D/anim/I3d_animation.h`).
#[derive(Debug, Clone, Default)]
pub struct I3dAnimationSet {
    pub ref_count: i32,
    pub options: u32,
}

impl I3dAnimationSet {
    /// `I3D_animation_set::SetOptions` (`Game.exe` RVA `0x7ad30`).
    pub fn set_options(&mut self, options: u32) {
        self.options = options;
    }
}

/// Camera frame (`I3D_camera` in `ls3df/I3D/frames/I3d_camera.h`).
#[derive(Debug, Clone)]
pub struct I3dCamera {
    pub fov_a: f32,
    pub ncp: f32,
    pub fcp: f32,
}

impl Default for I3dCamera {
    fn default() -> Self {
        Self {
            fov_a: 65.0_f32.to_radians(),
            ncp: 0.1,
            fcp: 1000.0,
        }
    }
}

impl I3dCamera {
    /// `I3D_camera::GetFOV` (`Game.exe` RVA `0x7ad90`).
    pub fn get_fov(&self) -> f32 {
        self.fov_a
    }
}

/// Dummy frame (`I3D_dummy` in `ls3df/I3D/frames/I3d_dummy.h`).
#[derive(Debug, Clone, Default)]
pub struct I3dDummy {
    pub bbox: I3dBbox,
    pub dummy_flags: u32,
}

impl I3dDummy {
    /// `I3D_dummy::SetBBox` (`Game.exe` RVA `0x146d10`).
    ///
    /// Ignores non-finite bounding boxes to prevent NaN/Inf contamination.
    pub fn set_bbox(&mut self, bb: I3dBbox) {
        if bb.is_finite() {
            self.bbox = bb;
        }
    }
}

/// Model frame (`I3D_model` in `ls3df/I3D/frames/I3d_model.h`).
#[derive(Debug, Clone, Default)]
pub struct I3dModel {
    pub file_name: Option<String>,
}

impl I3dModel {
    /// `I3D_model::GetFileName` (`Game.exe` RVA `0x7adc0`).
    ///
    /// Returns `""` when no file name is set, matching `file_name ? file_name : ""`.
    pub fn get_file_name(&self) -> &str {
        self.file_name.as_deref().unwrap_or("")
    }
}

/// Sound frame (`I3D_sound` in `ls3df/I3D/frames/I3d_sound.h`).
#[derive(Debug, Clone)]
pub struct I3dSound {
    pub volume: f32,
}

impl Default for I3dSound {
    fn default() -> Self {
        Self { volume: 1.0 }
    }
}

impl I3dSound {
    /// `I3D_sound::GetVolume` (`Game.exe` RVA `0x7ae20`).
    pub fn get_volume(&self) -> f32 {
        self.volume
    }
}

/// Face group (`I3D_face_group` in `ls3df/I3D/mesh/I3d_mesh.h`).
#[derive(Debug, Clone, Default)]
pub struct I3dFaceGroup {
    pub material: Option<MaterialId>,
    pub num_faces: i32,
}

impl I3dFaceGroup {
    /// `I3D_face_group::GetMaterial` (`Game.exe` RVA `0x7ad40`).
    pub fn get_material(&self) -> Option<MaterialId> {
        self.material
    }
}

/// Mesh level of detail (`I3D_mesh_level` in `ls3df/I3D/mesh/I3d_mesh.h`).
#[derive(Debug, Clone, Default)]
pub struct I3dMeshLevel {
    pub ref_count: i32,
    pub num_vertices: i32,
    pub num_fgroups: u32,
    pub mesh_flags: u32,
}

impl I3dMeshLevel {
    /// `I3D_mesh_level::NumFGroups` (`Game.exe` RVA `0x7ad50`).
    pub fn num_fgroups(&self) -> u32 {
        self.num_fgroups
    }
}

/// Mesh object (`I3D_mesh_object` in `ls3df/I3D/mesh/I3d_mesh.h`).
#[derive(Debug, Clone, Default)]
pub struct I3dMeshObject {
    pub ref_count: i32,
    pub num_lods: u32,
}

impl I3dMeshObject {
    /// `I3D_mesh_object::NumLODs` (`Game.exe` RVA `0x7ad60`).
    pub fn num_lods(&self) -> u32 {
        self.num_lods
    }
}

/// One lighting configuration of a lit object (`S_lit_level` in `ls3df/I3D/visuals/I3d_lit_object.h`).
#[derive(Debug, Clone, PartialEq)]
pub struct SLitLevel {
    pub constructed: bool,
    pub mode: u32,
    pub resolution: f32,
    pub angle: f32,
    pub lods: [Option<LitLodId>; I3D_MAX_LODS],
}

impl Default for SLitLevel {
    fn default() -> Self {
        Self {
            constructed: false,
            mode: 0,
            resolution: 5.0,
            angle: 45.0,
            lods: [None; I3D_MAX_LODS],
        }
    }
}

/// Lightmapped / vertex-lit visual (`I3D_lit_object` in `ls3df/I3D/visuals/I3d_lit_object.h`).
#[derive(Debug, Clone)]
pub struct I3dLitObject {
    pub active_level: i32,
    pub levels: [SLitLevel; I3D_MAX_LIT_LEVELS],
}

impl Default for I3dLitObject {
    fn default() -> Self {
        Self {
            active_level: 0,
            levels: std::array::from_fn(|_| SLitLevel::default()),
        }
    }
}

impl I3dLitObject {
    /// `I3D_lit_object::GetLevel` (`Game.exe` RVA `0x7ada0`), bounds-checked.
    pub fn get_level(&self, index: usize) -> Option<&SLitLevel> {
        self.levels.get(index)
    }
}

/// Mesh visual (`I3D_object` in `ls3df/I3D/visuals/I3d_object.h`).
#[derive(Debug, Clone, Default)]
pub struct I3dObject {
    pub mesh: Option<MeshObjectId>,
    pub cur_lod: u32,
    pub lightness: f32,
    pub transparency: f32,
    pub fade: f32,
}

impl I3dObject {
    /// `I3D_object::GetMesh` (`Game.exe` RVA `0x7ad80`).
    pub fn get_mesh(&self) -> Option<MeshObjectId> {
        self.mesh
    }
}

/// Base visual frame (`I3D_visual` in `ls3df/I3D/visuals/I3d_visual.h`).
#[derive(Debug, Clone)]
pub struct I3dVisual {
    pub visual_type: I3dVisualType,
    pub vis_flags: u32,
    pub sort_dist: f32,
}

impl Default for I3dVisual {
    fn default() -> Self {
        Self {
            visual_type: I3dVisualType::Object,
            vis_flags: 0,
            sort_dist: 0.0,
        }
    }
}

impl I3dVisual {
    /// `I3D_visual::GetVisualType` (`Game.exe` RVA `0x7ad70`).
    pub fn get_visual_type(&self) -> I3dVisualType {
        self.visual_type
    }
}

// ============================================================================
// Game tools (`game/tools.cpp` / `game/tools.h`)
// ============================================================================

/// Periodic game timer (`S_timer` in `game/tools.h`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct STimer {
    pub time: u32,
    pub period: u32,
}

impl Default for STimer {
    fn default() -> Self {
        Self::new()
    }
}

impl STimer {
    pub const fn new() -> Self {
        Self {
            time: 0,
            period: 200,
        }
    }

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

/// HUD compass (`C_compass` in `game/tools.h` / `game/tools.cpp`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct CCompass {
    pub frame: Option<FrameId>,
    pub size_x: i32,
    pub size_y: i32,
    pub pos_x: i32,
    pub pos_y: i32,
}

impl CCompass {
    pub const fn new() -> Self {
        Self {
            frame: None,
            size_x: 0,
            size_y: 0,
            pos_x: 0,
            pos_y: 0,
        }
    }

    /// `C_compass::Activate` (`Game.exe` RVA `0x15d770`).
    pub fn activate(&mut self, frm: Option<FrameId>, scrn_sx: i32, scrn_sy: i32) {
        self.pos_x = scrn_sx / 25;
        self.pos_y = scrn_sy / 40;
        self.size_x = scrn_sx / 15;
        self.size_y = scrn_sy / 20;
        self.frame = frm;
    }
}

/// Cinema letterbox bars (`C_silver_screen` in `game/tools.h` / `game/tools.cpp`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CSilverScreen {
    pub active: bool,
    pub moving: bool,
    pub speed: f32,
    pub amount: f32,
    pub direction: i32,
    pub ratio: f32,
}

impl Default for CSilverScreen {
    fn default() -> Self {
        Self::new()
    }
}

impl CSilverScreen {
    pub fn new() -> Self {
        Self {
            active: false,
            moving: false,
            speed: 1.0,
            amount: 0.0,
            direction: 0,
            ratio: 1.0_f32 / 1.85_f32,
        }
    }

    pub fn is_active(&self) -> bool {
        self.active
    }

    /// `C_silver_screen::Tick` (`Game.exe` RVA `0x15d810`).
    pub fn tick(&mut self, time: u32) {
        if !self.moving {
            return;
        }
        if !self.speed.is_finite() || !self.amount.is_finite() {
            self.moving = false;
            return;
        }
        let delta = ((time as f32 * 0.001_f32) * self.speed) * (self.direction as f32);
        if !delta.is_finite() {
            self.moving = false;
            return;
        }
        self.amount += delta;
        if self.amount > 1.0_f32 {
            self.amount = 1.0_f32;
            self.moving = false;
        } else if self.amount < 0.0_f32 {
            self.amount = 0.0_f32;
            self.active = false;
            self.moving = false;
        }
    }
}

/// Actor snapshot used during `CFire::tick` proximity checks.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FireActorSnapshot {
    pub id: ActorId,
    pub world_pos: SVector,
}

/// Host environment callbacks required by `CFire::init`, `CFire::tick`, and `CFire::destroy`.
pub trait FireHost {
    fn rnd_u32(&mut self, max: u32) -> u32;
    fn create_particle(
        &mut self,
        kind: i32,
        pos: SVector,
        dir: SVector,
        flags: u32,
        frame: Option<FrameId>,
    ) -> i32;
    fn destroy_particle(&mut self, handle: i32);
    fn create_sound_frame(&mut self) -> Option<SoundId>;
    fn construct_sound(&mut self, sound: SoundId, table_id: u32) -> bool;
    fn frame_matrix(&self, frame: FrameId) -> Option<SMatrix>;
    fn frame_actor(&self, frame: FrameId) -> Option<ActorId>;
    fn actor_world_pos(&self, actor: ActorId) -> Option<SVector>;
    fn sound_set_pos(&mut self, sound: SoundId, pos: SVector);
    fn scene_set_frame_sector(&mut self, sound: SoundId);
    fn sound_set_loop(&mut self, sound: SoundId, looped: bool);
    fn sound_update(&mut self, sound: SoundId);
    fn sound_set_on(&mut self, sound: SoundId, on: bool, update: bool);
    fn sound_set_volume(&mut self, sound: SoundId, volume: f32);
    fn sound_unlink(&mut self, sound: SoundId);
    fn sound_release(&mut self, sound: SoundId);
    fn active_actors(&self) -> Vec<FireActorSnapshot>;
    fn inactive_actors(&self) -> Vec<FireActorSnapshot>;
    fn hit_actor(
        &mut self,
        actor: ActorId,
        hit_type: u32,
        pos: SVector,
        dir: SVector,
        point: SVector,
        damage: f32,
    );
    fn traffic_fire(&mut self, pos: SVector, range_sq: f32, damage: f32);
}

/// Fire hazard instance (`C_fire` in `game/tools.h` / `game/tools.cpp`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CFire {
    pub pos: SVector,
    pub frame: Option<FrameId>,
    pub life: i32,
    pub range_sq: f32,
    pub damage: f32,
    pub timer: STimer,
    pub sound: Option<SoundId>,
    pub hurts: bool,
    pub particle: i32,
}

impl Default for CFire {
    fn default() -> Self {
        Self::new()
    }
}

impl CFire {
    // mafia-re 2a0d9f5 game/tools.cpp:164-173,239-250. The host Molotov
    // pool retains its own lifetime and uses these same timer and hit rules.
    pub fn damage_timer(jitter: u32) -> STimer {
        let mut timer = STimer::new();
        timer.reset(jitter.saturating_add(450));
        timer
    }

    pub fn damage_for_life(life_ms: i32, damage: f32) -> f32 {
        let raw = (life_ms as f32 * 0.001_f32) * damage;
        if raw.is_finite() {
            raw
        } else {
            0.0
        }
    }

    /// `C_fire::C_fire` (`Game.exe` RVA `0x15d880`).
    pub const fn new() -> Self {
        Self {
            pos: SVector::ZERO,
            frame: None,
            life: 0,
            range_sq: 0.0,
            damage: 0.0,
            timer: STimer::new(),
            sound: None,
            hurts: false,
            particle: -1,
        }
    }

    pub fn get_frame(&self) -> Option<FrameId> {
        self.frame
    }

    /// `C_fire::~C_fire` (`Game.exe` RVA `0x15d8a0`).
    ///
    /// Turns off, unlinks, and releases the fire's sound if present.
    pub fn destroy(&mut self, host: &mut impl FireHost) {
        if let Some(snd) = self.sound.take() {
            host.sound_set_on(snd, false, true);
            host.sound_unlink(snd);
            host.sound_release(snd);
        }
    }

    /// `C_fire::Init` (`Game.exe` RVA `0x15d8d0`).
    #[allow(clippy::too_many_arguments)]
    pub fn init(
        &mut self,
        at: SVector,
        frm: Option<FrameId>,
        time: i32,
        range: f32,
        dmg: f32,
        hurt: bool,
        host: &mut impl FireHost,
    ) {
        let safe_at = at.sanitize();
        let safe_range = if range.is_finite() { range } else { 0.0 };
        let range_sq = safe_range * safe_range;
        let safe_dmg = if dmg.is_finite() { dmg } else { 0.0 };

        self.pos = safe_at;
        self.frame = frm;
        self.life = time;
        self.range_sq = if range_sq.is_finite() { range_sq } else { 0.0 };
        self.damage = safe_dmg;
        self.timer = Self::damage_timer(host.rnd_u32(100));
        self.hurts = hurt;
        self.particle = host.create_particle(
            PARTICLE_FIRE,
            self.pos,
            SVector::new(0.0, 0.0, 1.0),
            0,
            self.frame,
        );

        if time >= FIRE_SOUND_TIME {
            if let Some(snd) = host.create_sound_frame() {
                if host.construct_sound(snd, SOUND_FIRE_BURNING) {
                    let mut p = self.pos;
                    if let Some(f) = self.frame {
                        if let Some(mat) = host.frame_matrix(f) {
                            let transformed = p.mul_matrix(&mat);
                            if transformed.is_finite() {
                                p = transformed;
                            }
                        }
                    }
                    host.sound_set_pos(snd, p);
                    host.scene_set_frame_sector(snd);
                    host.sound_set_loop(snd, true);
                    host.sound_update(snd);
                    host.sound_set_on(snd, true, false);
                    self.sound = Some(snd);
                } else {
                    host.sound_release(snd);
                    self.sound = None;
                }
            } else {
                self.sound = None;
            }
        } else {
            self.sound = None;
        }
    }

    /// `C_fire::Tick` (`Game.exe` RVA `0x15da80`).
    ///
    /// Returns `false` once the fire has burnt out (cleaning up its sound and particle).
    pub fn tick(&mut self, time: u32, host: &mut impl FireHost) -> bool {
        let dt = i32::try_from(time).unwrap_or(i32::MAX);
        self.life = self.life.saturating_sub(dt);
        if self.life < 0 {
            if let Some(snd) = self.sound.take() {
                host.sound_set_on(snd, false, false);
                host.sound_unlink(snd);
                host.sound_release(snd);
            }
            if self.particle > -1 {
                host.destroy_particle(self.particle);
                self.particle = -1;
            }
            return false;
        }

        if let Some(snd) = self.sound {
            if self.life < FIRE_SOUND_TIME {
                let mut vol = (self.life as f32) / (FIRE_SOUND_TIME as f32);
                if !vol.is_finite() || vol < 0.0 {
                    vol = 0.0;
                }
                host.sound_set_volume(snd, vol);
            }
        }

        if !self.hurts {
            return true;
        }
        if !self.timer.tick(time) {
            return true;
        }

        // Capture p before transforming self.pos by frame matrix, matching original C_fire::Tick.
        let p = self.pos;
        let mut act: Option<ActorId> = None;
        if let Some(f) = self.frame {
            if let Some(mat) = host.frame_matrix(f) {
                let transformed = self.pos.mul_matrix(&mat);
                if transformed.is_finite() {
                    self.pos = transformed;
                }
            }
            act = host.frame_actor(f);
        }

        let dmg = Self::damage_for_life(self.life, self.damage);

        let active = host.active_actors();
        for actor in active.iter().rev() {
            if Some(actor.id) == act {
                continue;
            }
            let dist_sq = actor.world_pos.sub(&p).square();
            if dist_sq.is_finite() && dist_sq < self.range_sq {
                host.hit_actor(actor.id, HIT_FIRE, p, p, p, dmg);
            }
        }

        let inactive = host.inactive_actors();
        for actor in inactive.iter().rev() {
            if Some(actor.id) == act {
                continue;
            }
            let dist_sq = actor.world_pos.sub(&p).square();
            if dist_sq.is_finite() && dist_sq < self.range_sq {
                host.hit_actor(actor.id, HIT_FIRE, p, p, p, dmg);
            }
        }

        if let Some(a) = act {
            if let Some(act_pos) = host.actor_world_pos(a) {
                let safe_act_pos = act_pos.sanitize();
                host.hit_actor(a, HIT_FIRE, safe_act_pos, safe_act_pos, safe_act_pos, dmg);
            }
        }

        host.traffic_fire(p, self.range_sq, dmg);
        true
    }
}

/// Sound parameter preset (`C_sound_table::S_sound_param` in `game/tools.h`).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct SSoundParam {
    pub param_type: u8,
    pub near_range: f32,
    pub far_range: f32,
    pub mid: f32,
    pub mid_vol: f32,
    pub in_angle: f32,
    pub out_angle: f32,
    pub volume: f32,
    pub out_vol: f32,
}

/// Sound entry (`C_sound_table::S_sound_table` in `game/tools.h`).
#[derive(Debug, Clone, PartialEq)]
pub struct SSoundTableEntry {
    pub name: Option<String>,
    pub id: u32,
    pub group: i32,
    pub file_names: [Option<String>; SOUND_TABLE_FILES],
    pub file_probability: [i32; SOUND_TABLE_FILES],
    pub num_files: u8,
    pub num_params: u8,
    pub visible: bool,
    pub params: [SSoundParam; SOUND_TABLE_PARAMS],
}

impl Default for SSoundTableEntry {
    fn default() -> Self {
        Self {
            name: None,
            id: 0,
            group: 0,
            file_names: std::array::from_fn(|_| None),
            file_probability: [0; SOUND_TABLE_FILES],
            num_files: 0,
            num_params: 0,
            visible: true,
            params: [SSoundParam::default(); SOUND_TABLE_PARAMS],
        }
    }
}

/// Game sound table (`C_sound_table` in `game/tools.h` / `game/tools.cpp`).
#[derive(Debug, Clone, PartialEq)]
pub struct CSoundTable {
    pub next_group_id: i32,
    pub next_sound_id: u32,
    pub tables: Vec<SSoundTableEntry>,
}

impl Default for CSoundTable {
    fn default() -> Self {
        Self::new()
    }
}

impl CSoundTable {
    /// `C_sound_table::C_sound_table` (`Game.exe` RVA `0x15edd0`).
    pub const fn new() -> Self {
        Self {
            next_group_id: 0,
            next_sound_id: 0,
            tables: Vec::new(),
        }
    }

    /// `C_sound_table::FreeTables` (`Game.exe` RVA `0x15ee60`).
    ///
    /// Releases every entry's owned name and 6 file-name slots from back to front and clears the table.
    pub fn free_tables(&mut self) {
        for entry in self.tables.iter_mut().rev() {
            entry.name = None;
            entry.file_names.fill(None);
        }
        self.tables.clear();
    }

    /// `C_sound_table::SetFileName` (`Game.exe` RVA `0x15f270`).
    ///
    /// Replaces `table.file_names[index]` with a copy of `file_name` (or `None`).
    /// Safely no-ops if `table` is `None` or `index >= SOUND_TABLE_FILES`.
    pub fn set_file_name(
        table: Option<&mut SSoundTableEntry>,
        index: usize,
        file_name: Option<&str>,
    ) {
        let Some(entry) = table else {
            return;
        };
        if index >= SOUND_TABLE_FILES {
            return;
        }
        entry.file_names[index] = None;
        if let Some(name) = file_name {
            entry.file_names[index] = Some(name.to_owned());
        }
    }
}

/// Emitted sound slot (`soundArena::S_sound` in `game/tools.h`).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct ArenaSound {
    pub pos: SVector,
    pub id: u32,
    pub time: u32,
    pub loudness: f32,
    pub range: f32,
    pub actor: Option<ActorId>,
}

/// AI sound contact (`ai_sound_contact` in `game/ai/jp_ai_entity.h`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AiSoundContact {
    pub pos: SVector,
    pub time: u32,
    pub id: u32,
    pub actor: Option<ActorId>,
    pub level: f32,
    pub level_change: f32,
}

/// Sensor sink invoked by `SoundArena::get_sounds`.
pub trait SoundSensorSink {
    fn new_sound_con(&mut self, contact: &AiSoundContact);
    fn cancel_sound_con(&mut self, actor: Option<ActorId>, id: u32);
}

/// Ring buffer of recent sounds audible to AI entities (`soundArena` in `game/tools.h` / `game/tools.cpp`).
#[derive(Debug, Clone, PartialEq)]
pub struct SoundArena {
    pub sounds: [ArenaSound; NUM_ARENA_SOUNDS],
    pub last: usize,
    pub next_clear: u32,
}

impl Default for SoundArena {
    fn default() -> Self {
        Self::new()
    }
}

impl SoundArena {
    pub const fn new() -> Self {
        Self {
            sounds: [ArenaSound {
                pos: SVector::ZERO,
                id: 0,
                time: 0,
                loudness: 0.0,
                range: 0.0,
                actor: None,
            }; NUM_ARENA_SOUNDS],
            last: 0,
            next_clear: 0,
        }
    }

    pub fn init(&mut self) {
        self.sounds.fill(ArenaSound::default());
        self.last = 0;
        self.next_clear = 0;
    }

    /// Whether every member holds its `Init` zero.
    pub fn is_cleared(&self) -> bool {
        *self == Self::default()
    }

    /// Stage a nonempty ring before testing the game's Init reset.
    pub fn stage(&mut self, id: u8, last: usize, next_clear: u32) {
        for sound in &mut self.sounds {
            sound.id = u32::from(id);
        }
        self.last = last;
        self.next_clear = next_clear;
    }

    /// `soundArena::SoundEmit` (`Game.exe` RVA `0x15fa50`).
    ///
    /// Every 2 seconds (`ARENA_SOUND_TIME`), clears slots older than 2 seconds.
    /// If `(actor, id)` is already present, updates that slot in place; otherwise writes the next ring slot.
    pub fn sound_emit(
        &mut self,
        pos: SVector,
        range: f32,
        loudness: f32,
        id: u32,
        actor: Option<ActorId>,
        game_time: u32,
    ) {
        let safe_pos = pos.sanitize();
        let safe_range = if range.is_finite() { range } else { 0.0 };
        let safe_loudness = if loudness.is_finite() { loudness } else { 0.0 };

        let since_clear = game_time.wrapping_sub(self.next_clear);
        if since_clear > 0 && since_clear < (u32::MAX / 2) {
            self.next_clear = game_time.wrapping_add(ARENA_SOUND_TIME);
            for slot in &mut self.sounds {
                if game_time.wrapping_sub(slot.time) > ARENA_SOUND_TIME {
                    slot.id = 0;
                    slot.actor = None;
                }
            }
        }

        for slot in &mut self.sounds {
            if slot.actor == actor && slot.id == id {
                slot.pos = safe_pos;
                slot.time = game_time;
                slot.loudness = safe_loudness;
                slot.range = safe_range;
                return;
            }
        }

        self.last = (self.last.wrapping_add(1)) % NUM_ARENA_SOUNDS;
        let slot = &mut self.sounds[self.last];
        slot.pos = safe_pos;
        slot.id = id;
        slot.time = game_time;
        slot.loudness = safe_loudness;
        slot.range = safe_range;
        slot.actor = actor;
    }

    /// `soundArena::GetSounds` (`Game.exe` RVA `0x15fba0`).
    ///
    /// Evaluates every active sound (skipping empty slots and sounds emitted by `entity_id`):
    /// loudness falls linearly to 0 at `range`; sounds louder than `1.05 - hear_quality` are clamped
    /// to `1.0` and reported via `new_sound_con`, otherwise cancelled via `cancel_sound_con`.
    pub fn get_sounds(
        &self,
        entity_id: ActorId,
        entity_world_pos: SVector,
        hear_quality: f32,
        sensors: &mut impl SoundSensorSink,
    ) {
        let listener_valid = entity_world_pos.is_finite() && hear_quality.is_finite();
        let threshold = 1.05_f32 - hear_quality;

        for slot in &self.sounds {
            if slot.id == 0 || slot.actor == Some(entity_id) {
                continue;
            }
            if !listener_valid
                || !slot.pos.is_finite()
                || !slot.loudness.is_finite()
                || !slot.range.is_finite()
                || slot.range <= 0.0
            {
                sensors.cancel_sound_con(slot.actor, slot.id);
                continue;
            }

            let dist = entity_world_pos.sub(&slot.pos).magnitude();
            let mut level = slot.loudness - (dist * slot.loudness) / slot.range;
            if level.is_finite() && level > threshold {
                if level > 1.0_f32 {
                    level = 1.0_f32;
                }
                let con = AiSoundContact {
                    pos: slot.pos,
                    time: slot.time,
                    id: slot.id,
                    actor: slot.actor,
                    level,
                    level_change: 0.0,
                };
                sensors.new_sound_con(&con);
            } else {
                sensors.cancel_sound_con(slot.actor, slot.id);
            }
        }
    }

    /// `soundArena::InvalidateActor` (`Game.exe` RVA `0x15fd10`).
    pub fn invalidate_actor(&mut self, actor: ActorId) {
        for slot in &mut self.sounds {
            if slot.actor == Some(actor) {
                slot.id = 0;
                slot.actor = None;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn approx_eq(a: f32, b: f32, eps: f32) -> bool {
        (a - b).abs() <= eps
    }

    // ------------------------------------------------------------------------
    // Math tests
    // ------------------------------------------------------------------------

    #[test]
    fn vector2_dot_and_square() {
        let a = SVector2::new(3.0, 4.0);
        let b = SVector2::new(-2.0, 5.0);
        assert!(approx_eq(a.dot(&b), 14.0, 1e-6));
        assert!(approx_eq(a.square(), 25.0, 1e-6));
        assert!(approx_eq(SVector2::ZERO.square(), 0.0, 1e-6));
    }

    #[test]
    fn vector3_operators_and_zero() {
        let mut v = SVector::new(2.0, -4.0, 6.0);
        assert_eq!(v.negate(), SVector::new(-2.0, 4.0, -6.0));

        v.mul_assign_scalar(0.5);
        assert_eq!(v, SVector::new(1.0, -2.0, 3.0));

        v.mul_assign_vec(&SVector::new(3.0, 2.0, -1.0));
        assert_eq!(v, SVector::new(3.0, -4.0, -3.0));

        v.sub_assign_vec(&SVector::new(1.0, -2.0, -5.0));
        assert_eq!(v, SVector::new(2.0, -2.0, 2.0));

        let d = v.div_scalar(2.0);
        assert!(approx_eq(d.x, 1.0, 1e-6));
        assert!(approx_eq(d.y, -1.0, 1e-6));
        assert!(approx_eq(d.z, 1.0, 1e-6));
        assert_eq!(v.div_scalar(0.0), SVector::ZERO);
        assert_eq!(v.div_scalar(f32::NAN), SVector::ZERO);

        v.div_assign_scalar(0.0);
        assert_eq!(v, SVector::new(2.0, -2.0, 2.0));
        v.div_assign_scalar(f32::INFINITY);
        assert_eq!(v, SVector::new(2.0, -2.0, 2.0));
        v.div_assign_scalar(4.0);
        assert!(approx_eq(v.x, 0.5, 1e-6));
        assert!(approx_eq(v.y, -0.5, 1e-6));
        assert!(approx_eq(v.z, 0.5, 1e-6));

        v.zero();
        assert_eq!(v, SVector::ZERO);
    }

    #[test]
    fn matrix_elem_zero_and_invert() {
        let mut m = SMatrix::identity();
        assert_eq!(m.elem(0, 0), Some(1.0));
        assert_eq!(m.elem_mut(4, 0), None);
        assert_eq!(m.elem_mut(0, 4), None);

        *m.elem_mut(0, 0).expect("valid") = 2.0;
        *m.elem_mut(1, 1).expect("valid") = 4.0;
        *m.elem_mut(2, 2).expect("valid") = 0.5;
        *m.elem_mut(3, 0).expect("valid") = 10.0;
        *m.elem_mut(3, 1).expect("valid") = -8.0;
        *m.elem_mut(3, 2).expect("valid") = 3.0;

        let p = SVector::new(1.0, 2.0, 3.0);
        let tp = p.mul_matrix(&m);

        assert!(m.invert());
        let roundtrip = tp.mul_matrix(&m);
        assert!(approx_eq(roundtrip.x, p.x, 1e-5));
        assert!(approx_eq(roundtrip.y, p.y, 1e-5));
        assert!(approx_eq(roundtrip.z, p.z, 1e-5));

        // Singular matrix resets to identity and returns false.
        m.zero();
        assert_eq!(m.elem(3, 3), Some(0.0));
        assert!(!m.invert());
        assert_eq!(m, SMatrix::identity());

        // Non-finite matrix resets to identity and returns false.
        *m.elem_mut(0, 0).expect("valid") = f32::NAN;
        assert!(!m.invert());
        assert_eq!(m, SMatrix::identity());
    }

    #[test]
    fn quat_arithmetic_matches_game_exe() {
        let q1 = SQuat::new(1.0, 2.0, 3.0, 4.0);
        let q2 = SQuat::new(5.0, 6.0, 7.0, 8.0);

        let sum = q1.add(&q2);
        assert_eq!(sum, SQuat::new(6.0, 8.0, 10.0, 12.0));

        // Game.exe S_quat::operator- subtracts s and adds v.
        let diff = q1.sub(&q2);
        assert_eq!(diff, SQuat::new(-4.0, 8.0, 10.0, 12.0));

        let scaled = q1.mul_scalar(2.0);
        assert_eq!(scaled, SQuat::new(2.0, 4.0, 6.0, 8.0));

        // Dot: v.Dot(q.v) + s * q.s = (2*6 + 3*7 + 4*8) + 1*5 = 12 + 21 + 32 + 5 = 70
        assert!(approx_eq(q1.dot(q2), 70.0, 1e-6));

        // Hamilton product: (0 + i) * (0 + j) = (0 + k)
        let mut qi = SQuat::new(0.0, 1.0, 0.0, 0.0);
        let qj = SQuat::new(0.0, 0.0, 1.0, 0.0);
        qi.mul_assign(&qj);
        assert_eq!(qi, SQuat::new(0.0, 0.0, 0.0, 1.0));
    }

    // ------------------------------------------------------------------------
    // I3D accessors tests
    // ------------------------------------------------------------------------

    #[test]
    fn i3d_scene_camera_sector_and_frame_assignment() {
        let mut scene = I3dScene::new(Some(1));
        scene.current_camera = Some(42);
        scene.sectors.push(I3dSectorVolume {
            id: 10,
            bounds: I3dBbox::new(SVector::new(-5.0, -5.0, -5.0), SVector::new(5.0, 5.0, 5.0)),
        });

        assert_eq!(scene.get_active_camera(), Some(42));
        assert_eq!(scene.get_primary_sector(), Some(1));

        let f_inside = I3dFrameRef {
            id: 100,
            world_pos: SVector::new(1.0, 0.0, -2.0),
        };
        assert_eq!(scene.set_frame_sector(&f_inside), Ls3dResult::Ok);
        assert_eq!(scene.frame_sectors.get(&100), Some(&10));

        let f_outside = I3dFrameRef {
            id: 101,
            world_pos: SVector::new(50.0, 0.0, 0.0),
        };
        assert_eq!(scene.set_frame_sector(&f_outside), Ls3dResult::Ok);
        assert_eq!(scene.frame_sectors.get(&101), Some(&1));

        let f_nan = I3dFrameRef {
            id: 102,
            world_pos: SVector::new(f32::NAN, 0.0, 0.0),
        };
        assert_eq!(scene.set_frame_sector(&f_nan), Ls3dResult::InvalidParams);
    }

    #[test]
    fn i3d_frame_mesh_and_visual_accessors() {
        let mut anim = I3dAnimationSet::default();
        anim.set_options(0x15);
        assert_eq!(anim.options, 0x15);

        let cam = I3dCamera {
            fov_a: 1.2,
            ..I3dCamera::default()
        };
        assert!(approx_eq(cam.get_fov(), 1.2, 1e-6));

        let mut dummy = I3dDummy::default();
        let valid_bb = I3dBbox::new(SVector::new(-1.0, -1.0, -1.0), SVector::new(1.0, 1.0, 1.0));
        dummy.set_bbox(valid_bb);
        assert_eq!(dummy.bbox, valid_bb);
        dummy.set_bbox(I3dBbox::new(
            SVector::new(f32::NAN, 0.0, 0.0),
            SVector::ZERO,
        ));
        assert_eq!(dummy.bbox, valid_bb);

        let mut model = I3dModel::default();
        assert_eq!(model.get_file_name(), "");
        model.file_name = Some("models\\car.4ds".to_owned());
        assert_eq!(model.get_file_name(), "models\\car.4ds");

        let sound = I3dSound { volume: 0.75 };
        assert!(approx_eq(sound.get_volume(), 0.75, 1e-6));

        let fg = I3dFaceGroup {
            material: Some(7),
            num_faces: 12,
        };
        assert_eq!(fg.get_material(), Some(7));

        let level = I3dMeshLevel {
            num_fgroups: 4,
            ..I3dMeshLevel::default()
        };
        assert_eq!(level.num_fgroups(), 4);

        let mesh = I3dMeshObject {
            num_lods: 3,
            ..I3dMeshObject::default()
        };
        assert_eq!(mesh.num_lods(), 3);

        let mut lit = I3dLitObject::default();
        lit.levels[2].constructed = true;
        lit.levels[2].mode = 2;
        assert_eq!(lit.get_level(2).map(|l| l.mode), Some(2));
        assert_eq!(lit.get_level(I3D_MAX_LIT_LEVELS), None);

        let obj = I3dObject {
            mesh: Some(99),
            ..I3dObject::default()
        };
        assert_eq!(obj.get_mesh(), Some(99));

        let vis = I3dVisual {
            visual_type: I3dVisualType::LitObject,
            ..I3dVisual::default()
        };
        assert_eq!(vis.get_visual_type(), I3dVisualType::LitObject);
    }

    // ------------------------------------------------------------------------
    // Game tools tests
    // ------------------------------------------------------------------------

    #[test]
    fn compass_activate_computes_hud_layout() {
        let mut compass = CCompass::new();
        compass.activate(Some(17), 800, 600);
        assert_eq!(compass.frame, Some(17));
        assert_eq!(compass.pos_x, 32);
        assert_eq!(compass.pos_y, 15);
        assert_eq!(compass.size_x, 53);
        assert_eq!(compass.size_y, 30);

        compass.activate(None, 1024, 768);
        assert_eq!(compass.frame, None);
        assert_eq!(compass.pos_x, 40);
        assert_eq!(compass.pos_y, 19);
        assert_eq!(compass.size_x, 68);
        assert_eq!(compass.size_y, 38);
    }

    #[test]
    fn silver_screen_tick_clamps_both_directions() {
        let mut ss = CSilverScreen::new();
        assert!(!ss.is_active());
        ss.tick(500);
        assert!(approx_eq(ss.amount, 0.0, 1e-6));

        ss.active = true;
        ss.moving = true;
        ss.direction = 1;
        ss.speed = 2.0;
        ss.tick(250);
        assert!(approx_eq(ss.amount, 0.5, 1e-6));
        assert!(ss.moving);

        ss.tick(500);
        assert!(approx_eq(ss.amount, 1.0, 1e-6));
        assert!(!ss.moving);
        assert!(ss.is_active());

        // Slide back out to 0 -> deactivates.
        ss.moving = true;
        ss.direction = -1;
        ss.tick(600);
        assert!(approx_eq(ss.amount, 0.0, 1e-6));
        assert!(!ss.moving);
        assert!(!ss.is_active());
    }

    struct MockFireHost {
        rnd_value: u32,
        next_particle: i32,
        next_sound: SoundId,
        construct_ok: bool,
        matrices: BTreeMap<FrameId, SMatrix>,
        frame_actors: BTreeMap<FrameId, ActorId>,
        actor_positions: BTreeMap<ActorId, SVector>,
        active: Vec<FireActorSnapshot>,
        inactive: Vec<FireActorSnapshot>,
        destroyed_particles: Vec<i32>,
        sound_events: Vec<String>,
        hits: Vec<(ActorId, u32, SVector, f32)>,
        traffic_fires: Vec<(SVector, f32, f32)>,
    }

    impl MockFireHost {
        fn new() -> Self {
            Self {
                rnd_value: 50,
                next_particle: 10,
                next_sound: 1,
                construct_ok: true,
                matrices: BTreeMap::new(),
                frame_actors: BTreeMap::new(),
                actor_positions: BTreeMap::new(),
                active: Vec::new(),
                inactive: Vec::new(),
                destroyed_particles: Vec::new(),
                sound_events: Vec::new(),
                hits: Vec::new(),
                traffic_fires: Vec::new(),
            }
        }
    }

    impl FireHost for MockFireHost {
        fn rnd_u32(&mut self, max: u32) -> u32 {
            if max == 0 {
                0
            } else {
                self.rnd_value % max
            }
        }
        fn create_particle(
            &mut self,
            _kind: i32,
            _pos: SVector,
            _dir: SVector,
            _flags: u32,
            _frame: Option<FrameId>,
        ) -> i32 {
            let h = self.next_particle;
            self.next_particle += 1;
            h
        }
        fn destroy_particle(&mut self, handle: i32) {
            self.destroyed_particles.push(handle);
        }
        fn create_sound_frame(&mut self) -> Option<SoundId> {
            let id = self.next_sound;
            self.next_sound += 1;
            Some(id)
        }
        fn construct_sound(&mut self, sound: SoundId, table_id: u32) -> bool {
            self.sound_events
                .push(format!("construct:{sound}:{table_id}"));
            self.construct_ok
        }
        fn frame_matrix(&self, frame: FrameId) -> Option<SMatrix> {
            self.matrices.get(&frame).copied()
        }
        fn frame_actor(&self, frame: FrameId) -> Option<ActorId> {
            self.frame_actors.get(&frame).copied()
        }
        fn actor_world_pos(&self, actor: ActorId) -> Option<SVector> {
            self.actor_positions.get(&actor).copied()
        }
        fn sound_set_pos(&mut self, sound: SoundId, _pos: SVector) {
            self.sound_events.push(format!("pos:{sound}"));
        }
        fn scene_set_frame_sector(&mut self, sound: SoundId) {
            self.sound_events.push(format!("sector:{sound}"));
        }
        fn sound_set_loop(&mut self, sound: SoundId, looped: bool) {
            self.sound_events.push(format!("loop:{sound}:{looped}"));
        }
        fn sound_update(&mut self, sound: SoundId) {
            self.sound_events.push(format!("update:{sound}"));
        }
        fn sound_set_on(&mut self, sound: SoundId, on: bool, update: bool) {
            self.sound_events.push(format!("on:{sound}:{on}:{update}"));
        }
        fn sound_set_volume(&mut self, sound: SoundId, volume: f32) {
            self.sound_events.push(format!("vol:{sound}:{volume:.2}"));
        }
        fn sound_unlink(&mut self, sound: SoundId) {
            self.sound_events.push(format!("unlink:{sound}"));
        }
        fn sound_release(&mut self, sound: SoundId) {
            self.sound_events.push(format!("release:{sound}"));
        }
        fn active_actors(&self) -> Vec<FireActorSnapshot> {
            self.active.clone()
        }
        fn inactive_actors(&self) -> Vec<FireActorSnapshot> {
            self.inactive.clone()
        }
        fn hit_actor(
            &mut self,
            actor: ActorId,
            hit_type: u32,
            pos: SVector,
            _dir: SVector,
            _point: SVector,
            damage: f32,
        ) {
            self.hits.push((actor, hit_type, pos, damage));
        }
        fn traffic_fire(&mut self, pos: SVector, range_sq: f32, damage: f32) {
            self.traffic_fires.push((pos, range_sq, damage));
        }
    }

    #[test]
    fn fire_lifecycle_init_tick_fade_hit_and_destroy() {
        let mut host = MockFireHost::new();
        let mut mat = SMatrix::identity();
        *mat.elem_mut(3, 0).expect("valid") = 5.0;
        host.matrices.insert(9, mat);
        host.frame_actors.insert(9, 77);
        host.actor_positions
            .insert(77, SVector::new(10.0, 0.0, 0.0));
        host.active.push(FireActorSnapshot {
            id: 1,
            world_pos: SVector::new(0.5, 0.0, 0.0),
        });
        host.active.push(FireActorSnapshot {
            id: 77,
            world_pos: SVector::new(0.0, 0.0, 0.0),
        });
        host.inactive.push(FireActorSnapshot {
            id: 2,
            world_pos: SVector::new(0.0, 1.0, 0.0),
        });
        host.inactive.push(FireActorSnapshot {
            id: 3,
            world_pos: SVector::new(100.0, 0.0, 0.0),
        });

        let mut fire = CFire::new();
        fire.init(SVector::ZERO, Some(9), 2500, 2.0, 10.0, true, &mut host);
        assert_eq!(fire.particle, 10);
        assert_eq!(fire.sound, Some(1));
        assert_eq!(fire.timer.period, 500);

        // First tick: 600 ms -> life = 1900 (< FIRE_SOUND_TIME => fade volume 0.95), timer fires (600 > 500).
        assert!(fire.tick(600, &mut host));
        assert_eq!(fire.life, 1900);
        // Active actor 1 hit, inactive actor 2 hit (3 out of range), frame actor 77 hit at its own pos.
        assert_eq!(host.hits.len(), 3);
        assert_eq!(host.hits[0].0, 1);
        assert_eq!(host.hits[1].0, 2);
        assert_eq!(host.hits[2].0, 77);
        assert_eq!(host.hits[2].2, SVector::new(10.0, 0.0, 0.0));
        assert!(approx_eq(host.hits[0].3, 19.0, 1e-4));
        assert_eq!(host.traffic_fires.len(), 1);
        assert!(host.sound_events.iter().any(|e| e == "vol:1:0.95"));

        // Burn out: tick 2000 ms -> life = -100 -> false, sound & particle cleaned up.
        assert!(!fire.tick(2000, &mut host));
        assert_eq!(fire.sound, None);
        assert_eq!(host.destroyed_particles, vec![10]);

        // Destructor on an active sound calls SetOn(false, true), unlink, release.
        let mut fire2 = CFire::new();
        fire2.init(SVector::ZERO, None, 3000, 1.0, 5.0, false, &mut host);
        let snd_id = fire2.sound.expect("sound allocated");
        fire2.destroy(&mut host);
        assert_eq!(fire2.sound, None);
        assert!(host
            .sound_events
            .iter()
            .any(|e| e == &format!("on:{snd_id}:false:true")));
    }

    #[test]
    fn sound_table_ctor_set_filename_and_free() {
        let mut st = CSoundTable::new();
        assert_eq!(st.next_group_id, 0);
        assert_eq!(st.next_sound_id, 0);

        let mut entry = SSoundTableEntry {
            name: Some("explosion".to_owned()),
            id: 1,
            ..SSoundTableEntry::default()
        };
        CSoundTable::set_file_name(Some(&mut entry), 0, Some("boom.wav"));
        assert_eq!(entry.file_names[0].as_deref(), Some("boom.wav"));
        CSoundTable::set_file_name(Some(&mut entry), 0, None);
        assert_eq!(entry.file_names[0], None);
        CSoundTable::set_file_name(Some(&mut entry), 5, Some("boom2.wav"));
        assert_eq!(entry.file_names[5].as_deref(), Some("boom2.wav"));
        // Out-of-bounds index and None table are safely ignored.
        CSoundTable::set_file_name(Some(&mut entry), SOUND_TABLE_FILES, Some("oob.wav"));
        CSoundTable::set_file_name(None, 0, Some("ignored.wav"));

        st.tables.push(entry);
        st.free_tables();
        assert!(st.tables.is_empty());
    }

    #[derive(Default)]
    struct MockSensors {
        contacts: Vec<AiSoundContact>,
        cancels: Vec<(Option<ActorId>, u32)>,
    }

    impl SoundSensorSink for MockSensors {
        fn new_sound_con(&mut self, contact: &AiSoundContact) {
            self.contacts.push(*contact);
        }
        fn cancel_sound_con(&mut self, actor: Option<ActorId>, id: u32) {
            self.cancels.push((actor, id));
        }
    }

    #[test]
    fn sound_arena_emit_get_sounds_and_invalidate() {
        let mut arena = SoundArena::new();
        arena.sound_emit(SVector::new(1.0, 0.0, 0.0), 10.0, 1.0, 5, Some(10), 100);
        // Updating same (actor, id) updates in place rather than advancing ring.
        let prev_last = arena.last;
        arena.sound_emit(SVector::new(2.0, 0.0, 0.0), 10.0, 1.5, 5, Some(10), 200);
        assert_eq!(arena.last, prev_last);
        assert_eq!(arena.sounds[prev_last].pos, SVector::new(2.0, 0.0, 0.0));

        // Emit a distant sound that will fail the hearing threshold.
        arena.sound_emit(SVector::new(50.0, 0.0, 0.0), 10.0, 0.5, 6, Some(20), 250);

        // Entity 30 at origin with hear_quality = 0.8 -> threshold = 0.25.
        // Sound 5 at x=2, range=10, loudness=1.5 -> level = 1.5 - 0.3 = 1.2 -> clamped to 1.0 (> 0.25).
        // Sound 6 at x=50, range=10, loudness=0.5 -> level = -2.0 -> cancelled.
        let mut sensors = MockSensors::default();
        arena.get_sounds(30, SVector::ZERO, 0.8, &mut sensors);
        assert_eq!(sensors.contacts.len(), 1);
        assert_eq!(sensors.contacts[0].id, 5);
        assert!(approx_eq(sensors.contacts[0].level, 1.0, 1e-6));
        assert_eq!(sensors.cancels, vec![(Some(20), 6)]);

        // Entity 10 ignores its own sound 5.
        let mut self_sensors = MockSensors::default();
        arena.get_sounds(10, SVector::ZERO, 0.8, &mut self_sensors);
        assert!(self_sensors.contacts.is_empty());
        assert_eq!(self_sensors.cancels, vec![(Some(20), 6)]);

        // Invalidate actor 10 clears sound 5.
        arena.invalidate_actor(10);
        assert_eq!(arena.sounds[prev_last].id, 0);
        assert_eq!(arena.sounds[prev_last].actor, None);

        // Expiry check: emitting at game_time = 5000 clears old sound 6 (5000 - 250 > 2000).
        arena.sound_emit(SVector::ZERO, 5.0, 1.0, 7, Some(30), 5000);
        let remaining_ids: Vec<u32> = arena
            .sounds
            .iter()
            .filter(|s| s.id != 0)
            .map(|s| s.id)
            .collect();
        assert_eq!(remaining_ids, vec![7]);
    }

    #[test]
    fn regression_sound_arena_next_clear_wraparound() {
        let mut arena = SoundArena::new();
        arena.next_clear = u32::MAX - 1000;
        // Emit near u32::MAX: next_clear wraps past u32::MAX instead of saturating permanently.
        arena.sound_emit(SVector::ZERO, 10.0, 1.0, 1, Some(10), u32::MAX - 500);
        assert_eq!(
            arena.next_clear,
            (u32::MAX - 500).wrapping_add(ARENA_SOUND_TIME)
        );

        // After wraparound, once more than ARENA_SOUND_TIME has elapsed, old sound 1 is pruned.
        arena.sound_emit(SVector::ZERO, 10.0, 1.0, 2, Some(20), 2000);
        let remaining_ids: Vec<u32> = arena
            .sounds
            .iter()
            .filter(|s| s.id != 0)
            .map(|s| s.id)
            .collect();
        assert_eq!(remaining_ids, vec![2]);
    }
}
