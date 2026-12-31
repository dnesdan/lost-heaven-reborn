//! Session owner of the `g_collision` level state (`gifCollision`, GAME
//! 0x647f48; mafia-re `fe7e746` game/collision/g_colls.h:178-247 and
//! g_c_glob.cpp). It holds what `LoadCollision` installs and
//! `DeleteCollsLevel` frees: the level (`level`, +0x284), its byte count
//! (`level_size`, +0x288), the moving objects' grid (`dyn_grid`, +0x28c),
//! `step_actor` (+0x2c4) and the never-cleared `LoadedLevel` global
//! (0x648238).
//!
//! Entries (Game.exe SHA-256 08398317…16ab27):
//! - `g_collision::DeleteCollsLevel` GAME 0x5c28d0 (g_c_glob.cpp:23-41).
//! - `g_collision::LoadCollision` GAME 0x5c2b70 (g_c_glob.cpp:123-317),
//!   instruction walk 0x5c2b70..0x5c3561 (REA ev_f037ca63).
//!
//! The per-link virtual at 0x5c2d04 is vtable +0x50 with argument 1. In the
//! LS3DF vtable order (mafia-re ls3df/I3D/I3D.h:345-368, 2745) that slot is
//! the visual's `SetSpace(true)`, which bakes the visual's vertices into
//! world space. The LOD0 lock at 0x5c2f34/0x5c2f3c is the mesh's `GetLOD(0)`
//! then `LockVertices(1)`, read-only and never released. Both are
//! [`CollisionLevelScene`] calls on the caller's live owners; the lock hands
//! back the mesh's own buffer ([`LodVertexBuffer`]), which the bound faces
//! keep and read when the native code dereferences their vertex pointers.
//!
//! The loader reads the source the way the native code does: the header,
//! link table and names before the links, then each part of the level data
//! at the step that first reads it. Nothing is validated ahead of the step
//! that reaches it, so an earlier scene effect (a `SetSpace`, a lock) is never
//! suppressed by a defect further on. The structural audit reader
//! (`lhr_assets::klz`) is a separate host intake and is not consulted here.
//!
//! The moving objects' cells, the free cells and the cells to check are the
//! [`dynamic`] part of this owner (`DynInsert`, `DynErase`, `DynUpdate`), and
//! the [`query`] part connects `DynSetNextCollOwner` (`0x5c3d10`),
//! `DynSetNextCollOwnerMult` (`0x5c3d60`), `LineInDynamics` (`0x5c5040`), and
//! `TestLineV` / `_TestLineV` (`0x5d5910` -> `0x5c6b10`) over the live level
//! and dynamic grid. The byte-address copies in `dynamic_collision_manager`
//! run over the vehicle-memory backend and are a separate owner.
#![forbid(unsafe_code)]

#[path = "game_collision_dynamic.rs"]
pub mod dynamic;
pub use dynamic::*;
#[path = "game_collision_query.rs"]
pub mod query;
pub use query::*;

use std::{cell::RefCell, collections::BTreeMap, fmt, rc::Rc};

use crate::{
    collision_prepare::{
        classify_triangle, load_triangle, CollisionPreparationError, PreparedCollisionTriangle,
        TrianglePreparationSource,
    },
    frame_transform::FrameKey,
    script_scheduler::ActorReferenceId,
};
use lhr_assets::klz::{PrimitiveId, PrimitiveKind};

/// tree.klz header magic `'GifC'` (g_c_glob.h:150), compared at 0x5c2bc0.
/// The version word is not compared.
pub const KLZ_MAGIC: u32 = 0x4366_6947;
/// Link flag: the frame must be a visual and is put into world space.
pub const KLZF_VISUAL: u32 = 0x1;
/// Face frame index selecting the level's own vertex pool (0x5c2f70).
pub const KLZ_LEVEL_VERTICES: u16 = 0x7fff;
/// `I3D_frame::GetType()` of a visual (frame +0x110 compared at 0x5c2cdf).
pub const FRAME_VISUAL: u32 = 1;
/// The whole-word property store of a disabled face (0x5c322a).
pub const VOLF_DISABLED: u32 = 0x20;
/// `VOLF_NONFACE | VOLF_DISABLED`: GrantCoherence's skip test (g_c_glob.cpp:57).
const VOLF_SKIP_COHERENCE: u32 = 0xa0;
/// `S_klz_header` (g_c_glob.h:152-159).
const HEADER_BYTES: usize = 0x18;
/// `tCollisionLevel` (g_c_glob.h:122-147), the level data's own header.
const LEVEL_HEADER_BYTES: usize = 0x68;
/// `tCollTreeLevel` (g_c_glob.h:109-116).
const CELL_HEADER_BYTES: i64 = 0x10;
/// The non-face arrays in file order, after the faces (g_c_glob.cpp:170-180),
/// with their count words in `tCollisionLevel`.
const VOLUME_ARRAYS: [(PrimitiveKind, usize); 5] = [
    (PrimitiveKind::Aabb, 0x40),
    (PrimitiveKind::XtObb, 0x38),
    (PrimitiveKind::Cylinder, 0x58),
    (PrimitiveKind::Obb, 0x50),
    (PrimitiveKind::Sphere, 0x48),
];
const FACE_COUNT: usize = 0x30;
const VERTEX_COUNT: usize = 0x60;
/// Host bound on the cell table (the dyn grid's bound as well).
const MAX_CELLS: i64 = 1 << 24;

/// A mesh LOD0 vertex buffer as its owner shares it: `LockVertices(1)`
/// returns a pointer into the live vertex storage, not a copy. This is a view
/// of that storage: the shared bytes, the level's first byte, the vertex
/// stride and the level's vertex count. Clones are the same view; equality is
/// identity (same storage and first byte). Reads return the current contents,
/// so a later write by the owner (a `SetSpace` bake, a deform) is seen.
///
/// The view is read-only: the collision code only reads through the native
/// pointer. Every write goes through the storage's owner (the CPU graphics
/// allocation's locked write, which also advances its revision for derived
/// data), never through this view. Reads take a checked shared borrow and
/// report an unreachable vertex (`None`) instead of panicking.
#[derive(Clone)]
pub struct LodVertexBuffer {
    bytes: Rc<RefCell<Vec<u8>>>,
    base: usize,
    stride: usize,
    count: usize,
}

/// Synthetic standalone LOD0 storage for collision tests: the owner of a
/// packed-position buffer (12-byte stride) that hands out read-only views and
/// alone writes, with a checked exclusive borrow.
#[cfg(test)]
pub(crate) struct StandaloneLodVertices {
    bytes: Rc<RefCell<Vec<u8>>>,
    count: usize,
}

#[cfg(test)]
impl StandaloneLodVertices {
    pub(crate) fn new(positions: Vec<[f32; 3]>) -> Self {
        let count = positions.len();
        let bytes = positions
            .into_iter()
            .flatten()
            .flat_map(f32::to_le_bytes)
            .collect();
        Self {
            bytes: Rc::new(RefCell::new(bytes)),
            count,
        }
    }
    pub(crate) fn view(&self) -> LodVertexBuffer {
        LodVertexBuffer {
            bytes: self.bytes.clone(),
            base: 0,
            stride: 12,
            count: self.count,
        }
    }
    /// The owner's write of a vertex position; false outside the buffer or
    /// while the storage is borrowed.
    pub(crate) fn set_position(&mut self, index: u16, position: [f32; 3]) -> bool {
        let at = usize::from(index) * 12;
        if usize::from(index) >= self.count {
            return false;
        }
        let Ok(mut bytes) = self.bytes.try_borrow_mut() else {
            return false;
        };
        match bytes.get_mut(at..at + 12) {
            Some(slot) => {
                for (axis, value) in position.into_iter().enumerate() {
                    slot[4 * axis..4 * axis + 4].copy_from_slice(&value.to_le_bytes());
                }
                true
            }
            None => false,
        }
    }
}

impl LodVertexBuffer {
    /// A view of `count` vertices of `stride` bytes at `base` in the owner's
    /// live storage; the position is each vertex's first three LE `f32`
    /// (`I3D_vertex::pos`). `None` for a stride shorter than a position.
    pub(crate) fn live(
        bytes: Rc<RefCell<Vec<u8>>>,
        base: usize,
        stride: usize,
        count: usize,
    ) -> Option<Self> {
        (stride >= 12).then_some(Self {
            bytes,
            base,
            stride,
            count,
        })
    }
    fn at(&self, index: u16) -> Option<usize> {
        let index = usize::from(index);
        (index < self.count)
            .then(|| index.checked_mul(self.stride)?.checked_add(self.base))
            .flatten()
    }
    /// The vertex's current position (`I3D_vertex::pos`); `None` outside the
    /// level, when the storage no longer reaches it, or while the owner holds
    /// it exclusively.
    pub fn position(&self, index: u16) -> Option<[f32; 3]> {
        let at = self.at(index)?;
        let bytes = self.bytes.try_borrow().ok()?;
        let word = |i: usize| {
            let start = at.checked_add(4 * i)?;
            let end = start.checked_add(4)?;
            let raw: [u8; 4] = bytes.get(start..end)?.try_into().ok()?;
            Some(f32::from_le_bytes(raw))
        };
        Some([word(0)?, word(1)?, word(2)?])
    }
    pub fn len(&self) -> usize {
        self.count
    }
    pub fn is_empty(&self) -> bool {
        self.count == 0
    }
    pub fn same_buffer(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.bytes, &other.bytes) && self.base == other.base
    }
}

impl PartialEq for LodVertexBuffer {
    fn eq(&self, other: &Self) -> bool {
        self.same_buffer(other)
    }
}

impl fmt::Debug for LodVertexBuffer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "LodVertexBuffer({:p}+{:#x}, {} vertices)",
            Rc::as_ptr(&self.bytes),
            self.base,
            self.count
        )
    }
}

/// The caller's live owners reached by `LoadCollision`, in native call order.
pub trait CollisionLevelScene {
    type Error;
    /// `dtaOpen` plus the whole-file read; `None` when `dtaOpen` fails.
    fn read_source(&mut self, name: &str) -> Result<Option<Vec<u8>>, Self::Error>;
    /// `driver->FindFrameFast(act_mission->scene, name)` (vtable +0x84).
    fn find_frame_fast(&mut self, name: &[u8]) -> Result<Option<FrameKey>, Self::Error>;
    /// Frame type word (+0x110), read directly by the native code.
    fn frame_type(&mut self, frame: FrameKey) -> Result<u32, Self::Error>;
    /// Visual vtable +0x50 with `true`: `SetSpace(true)`.
    fn set_visual_space_world(&mut self, frame: FrameKey) -> Result<(), Self::Error>;
    /// For a type-1 frame: `None` for a mirror (`'MIRR'`, +0x1d4) or a visual
    /// without mesh (+0x1e0), otherwise the mesh's own buffer from
    /// `GetMesh()->GetLOD(0)->LockVertices(1)`, shared with its owner.
    fn lock_lod0_vertices(
        &mut self,
        frame: FrameKey,
    ) -> Result<Option<LodVertexBuffer>, Self::Error>;
}

/// Native early returns of `LoadCollision`; the owner is left cleared.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum LoadCollisionOutcome {
    /// `dtaOpen` returned a negative handle (0x5c2b97).
    SourceAbsent,
    /// The header magic was not `'GifC'` (0x5c2bc8).
    MagicMismatch,
    /// The level was installed.
    Installed,
}

/// Where a host-reported stop happened inside `LoadCollision`.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum LoadCollisionStage {
    ReadSource,
    FindFrameFast { link: usize },
    FrameType { link: usize },
    SetSpace { link: usize },
    LockLod0 { link: usize },
}

/// Host errors. Native has no error results: these name either a caller
/// owner failure or source data whose native read leaves the buffer it
/// belongs to, or reads a host pointer, at the step that reaches it.
#[derive(Debug, PartialEq, Eq)]
pub enum LoadCollisionError<E> {
    Scene {
        stage: LoadCollisionStage,
        error: E,
    },
    /// Fewer than 0x18 header bytes, or a data offset beyond the file.
    TruncatedHeader,
    /// The link table runs past the file or past the data offset.
    LinkTable,
    /// A link's word or name outside the names block, or an unterminated name.
    LinkRecord {
        link: usize,
    },
    /// A link read that meets a word an earlier link rewrote with a host
    /// pointer (overlapping or shared link records).
    LinkAlias {
        link: usize,
    },
    /// The level data is shorter than its own 0x68-byte header.
    LevelHeader,
    /// A volume record outside the data, or its frame index past the links.
    VolumeRecord {
        primitive: PrimitiveId,
    },
    /// A face's vertex words outside the data.
    FaceRecord {
        triangle: usize,
    },
    /// A face's frame index past the links.
    FaceLink {
        triangle: usize,
    },
    /// A face index outside its frame's locked LOD0 vertices.
    FrameVertexIndex {
        triangle: usize,
    },
    /// A face whose host arithmetic left the evidenced numeric domain.
    Numeric {
        triangle: usize,
        error: CollisionPreparationError,
    },
    /// The cell table's dimensions are outside the host domain.
    CellTable,
    /// A cell's header or volume words outside the data.
    CellRecord {
        cell: usize,
    },
    /// A cell volume word that resolves to no record of its array; native
    /// `GrantCoherence` would dereference it.
    CellReference {
        cell: usize,
        reference: usize,
    },
    /// A level-pool face corner outside the pool, read by `GrantCoherence`.
    LevelVertexIndex {
        triangle: usize,
    },
    /// A non-face volume without the 0x80/0x20 skip bits in a cell: native
    /// `GrantCoherence` would classify it as a face.
    NonFaceClassification {
        primitive: PrimitiveId,
    },
    /// The moving objects' grid dimensions are outside the host domain.
    DynamicGrid,
    /// A load over a grid whose cells still list objects (host refusal, no
    /// effect; see [`GameCollision::delete_colls_level`]).
    DynamicObjectsPresent(usize),
}

/// The grid header of the level (tCollisionLevel +0x0..+0x24), read from the
/// level data.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CollisionLevelGrid {
    pub min_x: f32,
    pub min_z: f32,
    pub max_x: f32,
    pub max_z: f32,
    pub cell_size_x: f32,
    pub cell_size_z: f32,
    /// Native `int` cell counts.
    pub width: i32,
    pub height: i32,
    pub dyn_cell_size: f32,
}

/// The native steps that have rewritten the published level, in order.
#[derive(Clone, Copy, Debug, Eq, PartialEq, PartialOrd, Ord)]
pub enum CollisionLevelPhase {
    /// `level = data` (g_c_glob.cpp:164, right after `LoadedLevel` at
    /// 0x5c2d0f): published, arrays not yet set.
    Stored,
    /// The header's array pointers set from the counts.
    ArraysSet,
    /// Every volume's frame index replaced by its link's frame.
    VolumesBound,
    /// Every face's vertex words bound (LOD0 locks taken before this).
    FacesBound,
    /// The cell table built and every cell's volume words resolved.
    CellsBound,
    /// `GrantCoherence` completed: the load is complete.
    Coherent,
}

/// Where a face's vertex words point after loading (0x5c2f6c..0x5c3231).
#[derive(Clone, Debug, PartialEq)]
pub enum TriangleVertices {
    /// The level's own pool.
    Level([u16; 3]),
    /// The frame link's locked LOD0 buffer, read live through `buffer`.
    Frame {
        link: u16,
        indices: [u16; 3],
        buffer: LodVertexBuffer,
    },
    /// Disabled face whose frame had no vertices; the words stay unbound.
    Unbound { link: u16, indices: [u16; 3] },
}

#[derive(Clone, Debug, PartialEq)]
pub struct LevelTriangle {
    /// The face's live flags word (rewritten by binding and coherence).
    pub properties: u32,
    pub vertices: TriangleVertices,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct LevelVolume {
    pub primitive: PrimitiveId,
    pub properties: u32,
    /// The link's frame after resolution; native null stays `None`.
    pub frame: Option<FrameKey>,
}

/// A cell's volume word after the load's tag switch (g_c_glob.cpp:266-288).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CellVolume {
    /// A record of its array.
    Primitive(PrimitiveId),
    /// An unknown tag (left as stored), or an offset that does not land on a
    /// record of its array. Unread until something dereferences it.
    Unresolved(u32),
}

#[derive(Clone, Debug, PartialEq)]
pub struct LevelCell {
    pub max_y: f32,
    /// The cell's volume words in source order.
    pub references: Vec<CellVolume>,
}

/// Data offsets of the level's arrays, as the header pointers set them
/// (g_c_glob.cpp:165-181). Signed: native pointer arithmetic over `int`
/// widths may point before the data; such an offset fails when read.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct LevelLayout {
    faces: i64,
    volumes: [i64; 5],
    vertices: i64,
    cells: i64,
}

fn sanitize_collision_scalar(v: f32) -> f32 {
    if !v.is_finite() || v.abs() < 1e-11 {
        0.0
    } else {
        v.clamp(-1e11, 1e11)
    }
}

/// The level: tree.klz's data block read whole (native `level` is this
/// buffer) and the typed state the load has bound over it so far.
#[derive(Clone, Debug, PartialEq)]
pub struct CollisionLevel {
    data: Vec<u8>,
    layout: Option<LevelLayout>,
    phase: CollisionLevelPhase,
    /// Bound faces in array order; a stop during binding keeps the prefix.
    pub triangles: Vec<LevelTriangle>,
    /// Bound volumes: AABBs, XTOBBs, cylinders, OBBs, spheres.
    pub volumes: Vec<LevelVolume>,
    /// Built cells, row by row.
    pub cells: Vec<LevelCell>,
    permissive_original_data: bool,
}

/// `g_collision_header::flags` moving-surface bit (`COLLHF_MOVING`, mafia-re
/// c894500 game/collision/g_colls.h:144; `C_bridge::GameInit` GAME `0x5697ef`
/// and `0x56995a` `orl $0x10000`).
pub const COLLHF_MOVING: u32 = 0x0001_0000;

/// Order in which `g_collision::FindCollsByFrame` (GAME `0x5ca5c0`, RVA
/// `0x1ca5c0`) scans the five non-face level volume arrays:
/// `xtobbs` (+0x38/+0x3c, stride 0xb8), `aabbs` (+0x40/+0x44, stride 0x20),
/// `spheres` (+0x48/+0x4c, stride 0x18), `obbs` (+0x50/+0x54, stride 0xa0),
/// `cylinders` (+0x58/+0x5c, stride 0x14).
const FIND_COLLS_ORDER: [PrimitiveKind; 5] = [
    PrimitiveKind::XtObb,
    PrimitiveKind::Aabb,
    PrimitiveKind::Sphere,
    PrimitiveKind::Obb,
    PrimitiveKind::Cylinder,
];

impl CollisionLevel {
    fn stored(data: Vec<u8>) -> Self {
        Self {
            data,
            layout: None,
            phase: CollisionLevelPhase::Stored,
            triangles: Vec::new(),
            volumes: Vec::new(),
            cells: Vec::new(),
            permissive_original_data: false,
        }
    }

    pub fn phase(&self) -> CollisionLevelPhase {
        self.phase
    }

    fn bytes(&self, at: i64, len: usize) -> Option<&[u8]> {
        let start = usize::try_from(at).ok()?;
        self.data.get(start..start.checked_add(len)?)
    }
    fn word(&self, at: i64) -> Option<u32> {
        Some(u32::from_le_bytes(self.bytes(at, 4)?.try_into().ok()?))
    }
    fn float(&self, at: i64) -> Option<f32> {
        self.word(at).map(f32::from_bits)
    }
    fn count(&self, at: usize) -> Option<u32> {
        self.word(at as i64)
    }

    /// The grid header as the data holds it now; `None` while the data is
    /// shorter than its header.
    pub fn grid(&self) -> Option<CollisionLevelGrid> {
        if self.data.len() < LEVEL_HEADER_BYTES {
            return None;
        }
        Some(CollisionLevelGrid {
            min_x: self.float(0x0)?,
            min_z: self.float(0x4)?,
            max_x: self.float(0x8)?,
            max_z: self.float(0xc)?,
            cell_size_x: self.float(0x10)?,
            cell_size_z: self.float(0x14)?,
            width: self.word(0x18)? as i32,
            height: self.word(0x1c)? as i32,
            dyn_cell_size: self.float(0x20)?,
        })
    }

    /// The face's stored plane (`normal`, `d`), read from its record.
    pub fn triangle_plane(&self, index: usize) -> Option<[f32; 4]> {
        let raw = self.bytes(self.face_record(index)? + 16, 16)?;
        let mut plane = std::array::from_fn(|i| {
            let at = i * 4;
            f32::from_le_bytes([raw[at], raw[at + 1], raw[at + 2], raw[at + 3]])
        });
        if self.permissive_original_data {
            for value in &mut plane {
                *value = sanitize_collision_scalar(*value);
            }
        }
        Some(plane)
    }

    fn face_record(&self, index: usize) -> Option<i64> {
        let faces = self.layout?.faces;
        faces.checked_add(i64::try_from(index).ok()?.checked_mul(32)?)
    }

    /// A level-pool vertex, read from the pool when dereferenced.
    pub fn level_vertex(&self, index: u16) -> Option<[f32; 3]> {
        if u32::from(index) >= self.count(VERTEX_COUNT)? {
            return None;
        }
        let at = self.layout?.vertices + i64::from(index) * 12;
        Some([self.float(at)?, self.float(at + 4)?, self.float(at + 8)?])
    }

    /// One corner of a bound face, read live through its vertex word.
    pub fn triangle_vertex(&self, index: usize, corner: usize) -> Option<[f32; 3]> {
        match &self.triangles.get(index)?.vertices {
            TriangleVertices::Level(indices) => self.level_vertex(*indices.get(corner)?),
            TriangleVertices::Frame {
                indices, buffer, ..
            } => buffer.position(*indices.get(corner)?),
            TriangleVertices::Unbound { .. } => None,
        }
    }

    /// The face's current corner positions read through its vertex words.
    pub fn triangle_positions(&self, index: usize) -> Option<[[f32; 3]; 3]> {
        let mut vertices = [
            self.triangle_vertex(index, 0)?,
            self.triangle_vertex(index, 1)?,
            self.triangle_vertex(index, 2)?,
        ];
        if self.permissive_original_data {
            for vertex in &mut vertices {
                for value in vertex {
                    *value = sanitize_collision_scalar(*value);
                }
            }
            vertices.sort_by(|a, b| a[0].total_cmp(&b[0]));
        }
        Some(vertices)
    }

    /// In permissive mode, sort each active triangle's 3 vertex indices by
    /// sanitized `x` ascending before classification so `GrantCoherence`
    /// classifies against the sorted edge order.
    fn sort_permissive_triangle_vertices(&mut self) {
        let count = self.triangles.len();
        for index in 0..count {
            if self.triangles[index].properties & VOLF_SKIP_COHERENCE != 0 {
                continue;
            }
            let (Some(v0), Some(v1), Some(v2)) = (
                self.triangle_vertex(index, 0),
                self.triangle_vertex(index, 1),
                self.triangle_vertex(index, 2),
            ) else {
                continue;
            };
            let xs = [
                sanitize_collision_scalar(v0[0]),
                sanitize_collision_scalar(v1[0]),
                sanitize_collision_scalar(v2[0]),
            ];
            if xs[0] <= xs[1] && xs[1] <= xs[2] {
                continue;
            }
            let mut order = [0usize, 1, 2];
            order.sort_by(|&a, &b| xs[a].total_cmp(&xs[b]));
            match &mut self.triangles[index].vertices {
                TriangleVertices::Level(indices) | TriangleVertices::Frame { indices, .. } => {
                    let orig = *indices;
                    *indices = [orig[order[0]], orig[order[1]], orig[order[2]]];
                }
                TriangleVertices::Unbound { .. } => {}
            }
        }
    }

    /// In permissive mode, remove disabled/unbound triangle references from
    /// each cell and sort active triangle candidates by sanitized `vertices[0][0]`
    /// ascending (keeping non-triangle volumes first in their original order).
    fn sort_permissive_candidates(&mut self) {
        for cell_idx in 0..self.cells.len() {
            let refs = std::mem::take(&mut self.cells[cell_idx].references);
            let mut non_triangles = Vec::new();
            let mut triangles: Vec<(f32, CellVolume)> = Vec::new();
            for cell_ref in refs {
                match cell_ref {
                    CellVolume::Primitive(primitive)
                        if primitive.kind == PrimitiveKind::Triangle =>
                    {
                        let Some(entry) = self.triangles.get(primitive.index) else {
                            continue;
                        };
                        if entry.properties & VOLF_SKIP_COHERENCE != 0 {
                            continue;
                        }
                        let Some(positions) = self.triangle_positions(primitive.index) else {
                            continue;
                        };
                        triangles.push((positions[0][0], cell_ref));
                    }
                    other => non_triangles.push(other),
                }
            }
            triangles.sort_by(|a, b| a.0.total_cmp(&b.0));
            non_triangles.extend(triangles.into_iter().map(|(_, cell_ref)| cell_ref));
            self.cells[cell_idx].references = non_triangles;
        }
    }

    fn volume_slot(&self, primitive: PrimitiveId) -> Option<usize> {
        let mut start = 0;
        for (kind, count_at) in VOLUME_ARRAYS {
            let count = self.count(count_at)? as usize;
            if kind == primitive.kind {
                return (primitive.index < count).then_some(start + primitive.index);
            }
            start += count;
        }
        None
    }

    fn volume_slice(&self, target: PrimitiveKind) -> Option<&[LevelVolume]> {
        let mut start = 0;
        for (kind, count_at) in VOLUME_ARRAYS {
            let count = self.count(count_at)? as usize;
            if kind == target {
                return self.volumes.get(start..start + count);
            }
            start += count;
        }
        None
    }

    fn volume_record_base(&self, primitive: PrimitiveId) -> Option<usize> {
        let layout = self.layout?;
        let (array_idx, count_at) = VOLUME_ARRAYS
            .iter()
            .enumerate()
            .find_map(|(i, &(kind, count_at))| (kind == primitive.kind).then_some((i, count_at)))?;
        if primitive.index >= self.count(count_at)? as usize {
            return None;
        }
        let base = layout.volumes[array_idx].checked_add(
            i64::try_from(primitive.index)
                .ok()?
                .checked_mul(primitive.kind.stride() as i64)?,
        )?;
        let start = usize::try_from(base).ok()?;
        let end = start.checked_add(primitive.kind.stride())?;
        (end <= self.data.len()).then_some(start)
    }

    /// Look up the bound volume metadata for a non-face primitive.
    pub fn volume(&self, primitive: PrimitiveId) -> Option<&LevelVolume> {
        self.volumes.get(self.volume_slot(primitive)?)
    }

    /// Bitwise-OR `bits` into a non-face volume's `flags` dword (offset `0x0`
    /// of its KLZ record and `LevelVolume::properties`). Used by
    /// `C_bridge::GameInit` (`0x5697ef`/`0x56995a`) to set `COLLHF_MOVING`.
    pub fn or_volume_flags(&mut self, primitive: PrimitiveId, bits: u32) -> Result<u32, String> {
        let slot = self
            .volume_slot(primitive)
            .ok_or_else(|| format!("unknown collision volume {primitive:?}"))?;
        let base = self
            .volume_record_base(primitive)
            .ok_or_else(|| format!("collision volume {primitive:?} outside level buffer"))?;
        let volume = self
            .volumes
            .get_mut(slot)
            .ok_or_else(|| format!("unbound collision volume {primitive:?}"))?;
        let current = u32::from_le_bytes([
            self.data[base],
            self.data[base + 1],
            self.data[base + 2],
            self.data[base + 3],
        ]);
        let updated = current | bits;
        self.data[base..base + 4].copy_from_slice(&updated.to_le_bytes());
        volume.properties = updated;
        Ok(updated)
    }

    /// Overwrite the stored world `matrix` and `inv_matrix` of an `XtObb`
    /// (`0x38` / `0x78`) or `Obb` (`0x20` / `0x60`) level volume in place,
    /// matching `C_bridge::Update` (GAME `0x5685c4..0x5687c2`).
    pub fn set_volume_matrices(
        &mut self,
        primitive: PrimitiveId,
        matrix: [f32; 16],
        inv_matrix: [f32; 16],
    ) -> Result<(), String> {
        let (mat_off, inv_off) = match primitive.kind {
            PrimitiveKind::XtObb => (56usize, 120usize),
            PrimitiveKind::Obb => (32usize, 96usize),
            other => {
                return Err(format!(
                    "set_volume_matrices requires XtObb or Obb, got {other:?}"
                ));
            }
        };
        let base = self
            .volume_record_base(primitive)
            .ok_or_else(|| format!("collision volume {primitive:?} outside level buffer"))?;
        for (i, value) in matrix.into_iter().enumerate() {
            let at = base + mat_off + i * 4;
            self.data[at..at + 4].copy_from_slice(&value.to_le_bytes());
        }
        for (i, value) in inv_matrix.into_iter().enumerate() {
            let at = base + inv_off + i * 4;
            self.data[at..at + 4].copy_from_slice(&value.to_le_bytes());
        }
        Ok(())
    }

    /// Scan the five non-face volume arrays in native `FindCollsByFrame` order
    /// (`XtObb`, `Aabb`, `Sphere`, `Obb`, `Cylinder`) and push every volume
    /// bound to `frame` into `out`.
    pub fn find_colls_by_frame(&self, frame: FrameKey, out: &mut Vec<PrimitiveId>) -> usize {
        out.clear();
        for kind in FIND_COLLS_ORDER {
            if let Some(slice) = self.volume_slice(kind) {
                for vol in slice {
                    if vol.frame == Some(frame) {
                        out.push(vol.primitive);
                    }
                }
            }
        }
        out.len()
    }

    /// Read the stored geometry of one non-face volume record directly from
    /// `self.data` (using the `lhr_assets::klz` binary record layout).
    pub fn volume_geometry(
        &self,
        primitive: PrimitiveId,
    ) -> Option<crate::collision_volumes::VolumeGeometry> {
        use crate::collision_volumes::VolumeGeometry;
        let layout = self.layout?;
        let (array_idx, count_at) = VOLUME_ARRAYS
            .iter()
            .enumerate()
            .find_map(|(i, &(kind, count_at))| (kind == primitive.kind).then_some((i, count_at)))?;
        if primitive.index >= self.count(count_at)? as usize {
            return None;
        }
        let base = layout.volumes[array_idx].checked_add(
            i64::try_from(primitive.index)
                .ok()?
                .checked_mul(primitive.kind.stride() as i64)?,
        )?;
        let raw = self.bytes(base, primitive.kind.stride())?;
        let f = |offset: usize| {
            f32::from_le_bytes([
                raw[offset],
                raw[offset + 1],
                raw[offset + 2],
                raw[offset + 3],
            ])
        };
        let f3 = |offset: usize| [f(offset), f(offset + 4), f(offset + 8)];
        let f16 = |offset: usize| std::array::from_fn(|i| f(offset + i * 4));
        Some(match primitive.kind {
            PrimitiveKind::Aabb => VolumeGeometry::Aabb {
                min: f3(8),
                max: f3(20),
            },
            PrimitiveKind::XtObb => VolumeGeometry::XtObb {
                min: f3(8),
                max: f3(20),
                extent_min: f3(32),
                extent_max: f3(44),
                matrix: f16(56),
                inverse: f16(120),
            },
            PrimitiveKind::Cylinder => VolumeGeometry::Cylinder {
                center: [f(8), f(12)],
                radius: f(16),
            },
            PrimitiveKind::Obb => VolumeGeometry::Obb {
                extent_min: f3(8),
                extent_max: f3(20),
                matrix: f16(32),
                inverse: f16(96),
            },
            PrimitiveKind::Sphere => VolumeGeometry::Sphere {
                center: f3(8),
                radius: f(20),
            },
            PrimitiveKind::Triangle => return None,
        })
    }

    /// A cell volume word resolved as g_c_glob.cpp:266-288 does.
    fn resolve_cell_volume(&self, word: u32) -> CellVolume {
        let tag = (word >> 24) as u8;
        let Some(kind) = PrimitiveKind::ALL.into_iter().find(|k| k.tag() == tag) else {
            return CellVolume::Unresolved(word);
        };
        let count_at = if kind == PrimitiveKind::Triangle {
            FACE_COUNT
        } else {
            let Some(&(_, count_at)) = VOLUME_ARRAYS.iter().find(|(k, _)| *k == kind) else {
                return CellVolume::Unresolved(word);
            };
            count_at
        };
        let offset = (word & 0x00ff_ffff) as usize;
        let count = self.count(count_at).unwrap_or(0) as usize;
        if offset.is_multiple_of(kind.stride()) && offset / kind.stride() < count {
            CellVolume::Primitive(PrimitiveId {
                kind,
                index: offset / kind.stride(),
            })
        } else {
            CellVolume::Unresolved(word)
        }
    }
}

/// The moving objects' grid (S_dyn_grid, mafia-re c894500
/// game/collision/g_colls.h:186-193). Every cell is
/// null at load; the cells are [`dynamic`]'s.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DynamicCollisionGrid {
    pub min_x: f32,
    pub min_z: f32,
    pub cell_size_x: f32,
    pub cell_size_z: f32,
    pub width: u32,
    pub height: u32,
}

/// Live counts for owner disposal checks.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct GameCollisionCounts {
    pub levels: usize,
    pub dynamic_grids: usize,
    /// Objects listed in the grid's cells.
    pub dynamic_objects: usize,
}

/// Visible progress of the last `LoadCollision`, for diagnostics.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct LoadCollisionProgress {
    pub links: usize,
    /// Links whose resolution loop iteration completed (visited backwards).
    pub links_visited: usize,
    pub links_resolved: usize,
    pub set_space_calls: usize,
}

/// A link's first word after the loader rewrote it (`S_klz_frame`'s union,
/// g_c_glob.h:168-177): the flags in the file, then the frame, then the LOD0
/// vertices.
#[derive(Clone, Debug)]
enum LinkWord {
    Frame(FrameKey),
    Vertices(LodVertexBuffer),
    /// Bytes of a pointer word that a later overlapping write cut.
    Fragment,
}

/// The header, link table and names block (`frames`/`names`, freed at the
/// end of the load). Null writes store zero bytes; non-null writes store a
/// typed host pointer that no later read may reinterpret as bytes.
struct LinkBlock {
    bytes: Vec<u8>,
    table_end: usize,
    pointers: BTreeMap<usize, LinkWord>,
}

enum LinkRead {
    Bytes(u32),
    Pointer(LinkWord),
}

impl LinkBlock {
    fn link_offset(&self, link: usize) -> usize {
        let at = HEADER_BYTES + link * 4;
        u32::from_le_bytes([
            self.bytes[at],
            self.bytes[at + 1],
            self.bytes[at + 2],
            self.bytes[at + 3],
        ]) as usize
    }
    /// Offsets relative to the header made pointers into the names
    /// (g_c_glob.cpp:146-150); anything outside the names block is a host
    /// error.
    fn link_word_at(&self, link: usize) -> Option<usize> {
        let offset = self.link_offset(link);
        (offset >= self.table_end && offset.checked_add(4)? <= self.bytes.len()).then_some(offset)
    }
    fn touches_pointer(&self, start: usize, end: usize) -> bool {
        self.pointers
            .range(start.saturating_sub(3)..end)
            .next()
            .is_some()
    }
    fn read_word(&self, at: usize) -> Option<LinkRead> {
        if let Some(word) = self.pointers.get(&at) {
            return match word {
                LinkWord::Fragment => None,
                word => Some(LinkRead::Pointer(word.clone())),
            };
        }
        if self.touches_pointer(at, at + 4) {
            return None;
        }
        let raw: [u8; 4] = self.bytes.get(at..at.checked_add(4)?)?.try_into().ok()?;
        Some(LinkRead::Bytes(u32::from_le_bytes(raw)))
    }
    fn write_word(&mut self, at: usize, word: Option<LinkWord>) {
        let cut: Vec<usize> = self
            .pointers
            .range(at.saturating_sub(3)..at + 4)
            .map(|(&o, _)| o)
            .filter(|&o| o != at)
            .collect();
        for o in cut {
            self.pointers.insert(o, LinkWord::Fragment);
        }
        match word {
            Some(word) => {
                self.pointers.insert(at, word);
            }
            None => {
                self.pointers.remove(&at);
                self.bytes[at..at + 4].fill(0);
            }
        }
    }
    /// The link's name up to its NUL, inside the names block.
    fn name(&self, at: usize) -> Option<Vec<u8>> {
        let start = at + 4;
        let len = self.bytes.get(start..)?.iter().position(|&b| b == 0)?;
        if self.touches_pointer(start, start + len + 1) {
            return None;
        }
        Some(self.bytes[start..start + len].to_vec())
    }
    /// `frames[link]->frame`, after the links were resolved.
    fn frame(&self, link: usize) -> Option<Option<FrameKey>> {
        match self.read_word(self.link_word_at(link)?)? {
            LinkRead::Bytes(0) => Some(None),
            LinkRead::Pointer(LinkWord::Frame(frame)) => Some(Some(frame)),
            _ => None,
        }
    }
    /// `frames[link]->vertices`, after the LOD0 loop.
    fn vertices(&self, link: usize) -> Option<Option<LodVertexBuffer>> {
        match self.read_word(self.link_word_at(link)?)? {
            LinkRead::Bytes(0) => Some(None),
            LinkRead::Pointer(LinkWord::Vertices(buffer)) => Some(Some(buffer)),
            _ => None,
        }
    }
}

/// `gifCollision`: one per session, starting as the constructor leaves it
/// (GAME 0x5c4fa0: level, dyn_grid and step_actor null).
#[derive(Debug, Default)]
pub struct GameCollision {
    step_actor: Option<ActorReferenceId>,
    level: Option<CollisionLevel>,
    level_size: u32,
    dyn_grid: Option<DynamicCollisionGrid>,
    /// The grid's cells and cell lists; present exactly with `dyn_grid`.
    dyn_cells: Option<DynamicCells>,
    /// `+0x2b4..+0x2bc`: dynamic collision objects excluded by the next query
    /// (`DynSetNextCollOwner` GAME `0x5c3d10` / `DynSetNextCollOwnerMult`
    /// GAME `0x5c3d60`).
    next_coll_owners: Vec<DynamicCollisionKey>,
    /// `+0x2b0`: companion flag word stored by `DynSetNextCollOwner*`.
    next_coll_flag: i32,
    loaded_level: bool,
    progress: LoadCollisionProgress,
    permissive_original_data: bool,
}

impl GameCollision {
    pub fn set_permissive_original_data(&mut self, enabled: bool) {
        self.permissive_original_data = enabled;
        if let Some(level) = self.level.as_mut() {
            level.permissive_original_data = enabled;
            if enabled && level.phase == CollisionLevelPhase::Coherent {
                level.sort_permissive_triangle_vertices();
                let _ = grant_coherence::<std::convert::Infallible>(level);
                level.sort_permissive_candidates();
            }
        }
    }

    pub fn permissive_original_data(&self) -> bool {
        self.permissive_original_data
    }

    /// The published level, complete or as far as an interrupted load bound
    /// it (see [`CollisionLevel::phase`]).
    pub fn level(&self) -> Option<&CollisionLevel> {
        self.level.as_ref()
    }
    pub fn level_mut(&mut self) -> Option<&mut CollisionLevel> {
        self.level.as_mut()
    }
    /// GAME `0x5ca5c0` (RVA `0x1ca5c0`) `g_collision::FindCollsByFrame`:
    /// with no installed level returns `0` without touching `out` (`0x5ca5c9`..
    /// `0x5ca5d0`); otherwise clears `out` and appends every non-face level
    /// volume whose bound frame is `frame` in native array order (`XtObb`,
    /// `Aabb`, `Sphere`, `Obb`, `Cylinder`), returning `out.len()`.
    pub fn find_colls_by_frame(&self, frame: FrameKey, out: &mut Vec<PrimitiveId>) -> usize {
        let Some(level) = self.level.as_ref() else {
            return 0;
        };
        level.find_colls_by_frame(frame, out)
    }
    pub fn level_size(&self) -> u32 {
        self.level_size
    }
    pub fn dynamic_grid(&self) -> Option<&DynamicCollisionGrid> {
        self.dyn_grid.as_ref()
    }
    pub fn step_actor(&self) -> Option<ActorReferenceId> {
        self.step_actor
    }
    /// `C_human::MovementIntern` stores its human here around a step test.
    pub fn set_step_actor(&mut self, actor: Option<ActorReferenceId>) {
        self.step_actor = actor;
    }
    /// GAME `0x5c3d10` (RVA `0x1c3d10`) `g_collision::DynSetNextCollOwner`:
    /// sets the single excluded dynamic object (`Some(owner)` -> count 1,
    /// `None` -> count 0) and stores `flag` at `+0x2b0`.
    pub fn dyn_set_next_coll_owner(&mut self, owner: Option<DynamicCollisionKey>, flag: i32) {
        self.next_coll_owners.clear();
        if let Some(key) = owner {
            self.next_coll_owners.push(key);
        }
        self.next_coll_flag = flag;
    }
    /// GAME `0x5c3d60` (RVA `0x1c3d60`) `g_collision::DynSetNextCollOwnerMult`:
    /// sets the excluded dynamic objects (`Some(owners)` -> `owners.len()`,
    /// `None` -> count 0) and stores `flag` at `+0x2b0`.
    pub fn dyn_set_next_coll_owner_mult(
        &mut self,
        owners: Option<&[DynamicCollisionKey]>,
        flag: i32,
    ) {
        self.next_coll_owners.clear();
        if let Some(keys) = owners {
            self.next_coll_owners.extend_from_slice(keys);
        }
        self.next_coll_flag = flag;
    }
    pub fn next_coll_owners(&self) -> &[DynamicCollisionKey] {
        &self.next_coll_owners
    }
    pub fn next_coll_flag(&self) -> i32 {
        self.next_coll_flag
    }
    /// The `LoadedLevel` global: set by a load past link resolution, never
    /// cleared (not even by `DeleteCollsLevel`).
    pub fn loaded_level(&self) -> bool {
        self.loaded_level
    }
    pub fn load_progress(&self) -> LoadCollisionProgress {
        self.progress
    }
    pub fn counts(&self) -> GameCollisionCounts {
        GameCollisionCounts {
            levels: usize::from(self.level.is_some()),
            dynamic_grids: usize::from(self.dyn_grid.is_some()),
            dynamic_objects: self.dynamic_entry_count(),
        }
    }

    /// `g_collision::DeleteCollsLevel`, GAME 0x5c28d0: the level and its cell
    /// table freed, then the dynamic grid with its cells, and only in that
    /// arm the free and pending lists emptied. `level_size`, `step_actor` and
    /// `LoadedLevel` are left as they are.
    ///
    /// Refused with no effect while a cell lists an object (a host refusal;
    /// native code has none): natively this frees the slot array but not
    /// the cells, which leak here and are freed only by `DynWipeOut`, so
    /// the object's cell word would name a cell no grid holds (and, after
    /// `GameDone`'s `DynWipeOut`, a freed one). Without objects the cells
    /// are dropped with the grid.
    pub fn delete_colls_level(&mut self) -> Result<(), DynamicCollisionError> {
        let objects = self.dynamic_entry_count();
        if objects != 0 {
            return Err(DynamicCollisionError::ObjectsRemain(objects));
        }
        self.level = None;
        self.dyn_grid = None;
        self.dyn_cells = None;
        Ok(())
    }

    /// `C_game::Done`'s `gifCollision.GameDone()` (mafia-re c894500
    /// game/mission/game.cpp:1379; GAME 0x5d5900 is `DynWipeOut` then
    /// `DeleteCollsLevel`). `DynWipeOut` (0x5c3da0, mafia-re c894500
    /// game/collision/g_c_glob.cpp:470-519, 86.37%) is not ported: with no
    /// object listed it frees only
    /// the cells, which the grid's deletion drops here; with objects listed
    /// this refuses with no effect (their owners must erase them first).
    pub fn game_done(&mut self) -> Result<(), DynamicCollisionError> {
        self.delete_colls_level()
    }

    /// `g_collision::LoadCollision(name, dyn)`, GAME 0x5c2b70, in native
    /// order. `step_actor` is cleared and the previous level deleted before
    /// the source is opened, so an absent or foreign file leaves the owner
    /// empty. `level_size` is stored before link resolution; the level is
    /// published right after it (with `LoadedLevel`), before any of its
    /// arrays is read, and every later step rewrites the published level in
    /// place. A stop keeps the reached scene effects and every completed
    /// step: the level (at its [`CollisionLevel::phase`]) and, once built,
    /// the dynamic grid.
    pub fn load_collision<S: CollisionLevelScene>(
        &mut self,
        name: &str,
        dynamic: bool,
        scene: &mut S,
    ) -> Result<LoadCollisionOutcome, LoadCollisionError<S::Error>> {
        // Host refusal before any effect: the native deletion would leave
        // listed objects naming freed cells.
        let objects = self.dynamic_entry_count();
        if objects != 0 {
            return Err(LoadCollisionError::DynamicObjectsPresent(objects));
        }
        self.step_actor = None;
        self.delete_colls_level().map_err(|err| match err {
            DynamicCollisionError::ObjectsRemain(count) => {
                LoadCollisionError::DynamicObjectsPresent(count)
            }
            DynamicCollisionError::ForeignCell(_) => {
                LoadCollisionError::DynamicObjectsPresent(objects)
            }
        })?;
        self.progress = LoadCollisionProgress::default();
        let fail = |stage| move |error| LoadCollisionError::Scene { stage, error };
        let Some(mut bytes) = scene
            .read_source(name)
            .map_err(fail(LoadCollisionStage::ReadSource))?
        else {
            return Ok(LoadCollisionOutcome::SourceAbsent);
        };
        // dtaRead(0x18) keeps the bytes that exist, so the magic compare at
        // 0x5c2bc0 sees a short file's real first word; only a matching
        // magic goes on to need the whole header.
        if bytes.len() >= 4
            && u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]) != KLZ_MAGIC
        {
            return Ok(LoadCollisionOutcome::MagicMismatch);
        }
        if bytes.len() < HEADER_BYTES {
            return Err(LoadCollisionError::TruncatedHeader);
        }
        let word = |at: usize| {
            u32::from_le_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]])
        };
        let data_offset = word(8) as usize;
        let link_count = word(12) as usize;
        if data_offset > bytes.len() {
            return Err(LoadCollisionError::TruncatedHeader);
        }
        // `frames` (num_frames words) then `names` up to the data offset.
        let table_end = link_count
            .checked_mul(4)
            .and_then(|n| n.checked_add(HEADER_BYTES))
            .filter(|&end| end <= data_offset)
            .ok_or(LoadCollisionError::LinkTable)?;
        // 0x5c2c4e: the data size is stored before the links are resolved.
        self.level_size = u32::try_from(bytes.len() - data_offset)
            .map_err(|_| LoadCollisionError::TruncatedHeader)?;
        let data = bytes.split_off(data_offset);
        let mut links = LinkBlock {
            bytes,
            table_end,
            pointers: BTreeMap::new(),
        };
        self.progress.links = link_count;

        // 0x5c2c92..0x5c2d0b: backwards; the lookup overwrites the flags
        // word, a non-visual result of a visual link is dropped, a surviving
        // visual result is put into world space.
        for index in (0..link_count).rev() {
            let at = links
                .link_word_at(index)
                .ok_or(LoadCollisionError::LinkRecord { link: index })?;
            let flags = match links.read_word(at) {
                Some(LinkRead::Bytes(flags)) => flags,
                // The flags word holds an earlier link's pointer.
                _ => return Err(LoadCollisionError::LinkAlias { link: index }),
            };
            let link_name = match links.name(at) {
                Some(link_name) => link_name,
                None if links.bytes[at + 4..].contains(&0) => {
                    return Err(LoadCollisionError::LinkAlias { link: index })
                }
                None => return Err(LoadCollisionError::LinkRecord { link: index }),
            };
            let mut frame = scene
                .find_frame_fast(&link_name)
                .map_err(fail(LoadCollisionStage::FindFrameFast { link: index }))?;
            links.write_word(at, frame.map(LinkWord::Frame));
            if flags & KLZF_VISUAL != 0 {
                if let Some(found) = frame {
                    let kind = scene
                        .frame_type(found)
                        .map_err(fail(LoadCollisionStage::FrameType { link: index }))?;
                    if kind != FRAME_VISUAL {
                        frame = None;
                        links.write_word(at, None);
                    }
                }
                if let Some(found) = frame {
                    self.progress.set_space_calls += 1;
                    scene
                        .set_visual_space_world(found)
                        .map_err(fail(LoadCollisionStage::SetSpace { link: index }))?;
                }
            }
            self.progress.links_visited += 1;
            self.progress.links_resolved += usize::from(frame.is_some());
        }
        self.loaded_level = true;
        // g_c_glob.cpp:164: `level = data`, published before its arrays are set.
        let permissive = self.permissive_original_data;
        let mut stored_level = CollisionLevel::stored(data);
        stored_level.permissive_original_data = permissive;
        let level = self.level.insert(stored_level);

        // g_c_glob.cpp:165-181: the array pointers from the header's counts.
        let Some(grid) = level.grid() else {
            return Err(LoadCollisionError::LevelHeader);
        };
        let header = |at| {
            level
                .count(at)
                .map(i64::from)
                .ok_or(LoadCollisionError::LevelHeader)
        };
        let faces = LEVEL_HEADER_BYTES as i64
            + 4 * (i64::from(grid.width) + 1)
            + 4 * (i64::from(grid.height) + 2);
        let mut cursor = faces + header(FACE_COUNT)? * 32;
        let mut volumes = [0i64; 5];
        for (slot, (kind, count_at)) in volumes.iter_mut().zip(VOLUME_ARRAYS) {
            *slot = cursor;
            cursor += header(count_at)? * kind.stride() as i64;
        }
        let vertices = cursor;
        let cells = vertices + header(VERTEX_COUNT)? * 12 + 4;
        level.layout = Some(LevelLayout {
            faces,
            volumes,
            vertices,
            cells,
        });
        level.phase = CollisionLevelPhase::ArraysSet;

        // 0x5c2e05..0x5c2efb: each volume's frame index replaced by the
        // link's frame, AABBs, XTOBBs, cylinders, OBBs, spheres.
        for (array, (kind, count_at)) in VOLUME_ARRAYS.into_iter().enumerate() {
            let volume_count = level
                .count(count_at)
                .ok_or(LoadCollisionError::LevelHeader)? as usize;
            for index in 0..volume_count {
                let primitive = PrimitiveId { kind, index };
                let at = volumes[array] + (index * kind.stride()) as i64;
                let (Some(properties), Some(link)) = (level.word(at), level.word(at + 4)) else {
                    return Err(LoadCollisionError::VolumeRecord { primitive });
                };
                let frame = (link as usize)
                    .lt(&link_count)
                    .then(|| links.frame(link as usize))
                    .ok_or(LoadCollisionError::VolumeRecord { primitive })?
                    .ok_or(LoadCollisionError::LinkAlias {
                        link: link as usize,
                    })?;
                level.volumes.push(LevelVolume {
                    primitive,
                    properties,
                    frame,
                });
            }
        }
        level.phase = CollisionLevelPhase::VolumesBound;

        // 0x5c2f05..0x5c2f4e: backwards; a type-1 frame's LOD0 lock, null
        // otherwise. The frame and its type are reread live.
        for index in (0..link_count).rev() {
            let at = links
                .link_word_at(index)
                .ok_or(LoadCollisionError::LinkRecord { link: index })?;
            let frame = match links.read_word(at) {
                Some(LinkRead::Bytes(0)) => None,
                Some(LinkRead::Pointer(LinkWord::Frame(frame))) => Some(frame),
                _ => return Err(LoadCollisionError::LinkAlias { link: index }),
            };
            let mut vertices = None;
            if let Some(frame) = frame {
                if scene
                    .frame_type(frame)
                    .map_err(fail(LoadCollisionStage::FrameType { link: index }))?
                    == FRAME_VISUAL
                {
                    vertices = scene
                        .lock_lod0_vertices(frame)
                        .map_err(fail(LoadCollisionStage::LockLod0 { link: index }))?;
                }
            }
            links.write_word(at, vertices.map(LinkWord::Vertices));
        }

        // 0x5c2f6c..0x5c3248: faces bound to their vertices; a frame face
        // without vertices, or with near-coincident corners, is disabled.
        // Frame corners are read from the live buffer as they are bound.
        let face_count = level
            .count(FACE_COUNT)
            .ok_or(LoadCollisionError::LevelHeader)? as usize;
        for index in 0..face_count {
            let at = faces + index as i64 * 32;
            let record = level
                .bytes(at, 16)
                .ok_or(LoadCollisionError::FaceRecord { triangle: index })?;
            let w = |i: usize| {
                let off = i * 4;
                u32::from_le_bytes([
                    record[off],
                    record[off + 1],
                    record[off + 2],
                    record[off + 3],
                ])
            };
            let mut properties = w(0);
            let indices = [w(1), w(2), w(3)].map(|v| v as u16);
            let link = (w(1) >> 16) as u16;
            let vertices = if link == KLZ_LEVEL_VERTICES {
                TriangleVertices::Level(indices)
            } else {
                let buffer = (usize::from(link) < link_count)
                    .then(|| links.vertices(usize::from(link)))
                    .ok_or(LoadCollisionError::FaceLink { triangle: index })?
                    .ok_or(LoadCollisionError::LinkAlias {
                        link: usize::from(link),
                    })?;
                match buffer {
                    Some(buffer) => {
                        let corner = |i: u16| {
                            buffer
                                .position(i)
                                .ok_or(LoadCollisionError::FrameVertexIndex { triangle: index })
                        };
                        let corners = [
                            corner(indices[0])?,
                            corner(indices[1])?,
                            corner(indices[2])?,
                        ];
                        // The plane is carried, not read, by the binding test.
                        if permissive {
                            let sanitized_corners =
                                corners.map(|v| v.map(sanitize_collision_scalar));
                            match load_triangle(
                                properties,
                                sanitized_corners,
                                [0.0; 4],
                                TrianglePreparationSource::Frame,
                            ) {
                                Ok(prepared) => properties = prepared.properties,
                                Err(_) => properties = VOLF_DISABLED,
                            }
                        } else {
                            properties = load_triangle(
                                properties,
                                corners,
                                [0.0; 4],
                                TrianglePreparationSource::Frame,
                            )
                            .map_err(|error| LoadCollisionError::Numeric {
                                triangle: index,
                                error,
                            })?
                            .properties;
                        }
                        TriangleVertices::Frame {
                            link,
                            indices,
                            buffer,
                        }
                    }
                    None => {
                        properties = VOLF_DISABLED;
                        TriangleVertices::Unbound { link, indices }
                    }
                }
            };
            level.triangles.push(LevelTriangle {
                properties,
                vertices,
            });
        }
        level.phase = CollisionLevelPhase::FacesBound;

        // 0x5c324e..0x5c33a9: the cell table, row by row. Non-positive
        // dimensions run no iteration.
        let (width, height) = (i64::from(grid.width), i64::from(grid.height));
        if width > 0 && height > 0 && width.saturating_mul(height) > MAX_CELLS {
            return Err(LoadCollisionError::CellTable);
        }
        let mut cursor = cells;
        for cell in 0..(width.max(0) * height.max(0)) as usize {
            let count = level
                .word(cursor)
                .filter(|_| level.bytes(cursor, CELL_HEADER_BYTES as usize).is_some())
                .ok_or(LoadCollisionError::CellRecord { cell })?;
            let max_y = level
                .float(cursor + 12)
                .ok_or(LoadCollisionError::CellRecord { cell })?;
            let words = cursor + CELL_HEADER_BYTES;
            let references = (0..i64::from(count))
                .map(|i| {
                    level
                        .word(words + 4 * i)
                        .map(|w| level.resolve_cell_volume(w))
                })
                .collect::<Option<Vec<_>>>()
                .ok_or(LoadCollisionError::CellRecord { cell })?;
            // The words, a byte per volume (not read here), aligned to 4.
            cursor = words + 5 * i64::from(count) + i64::from((4 - (count & 3)) & 3);
            level.cells.push(LevelCell { max_y, references });
        }
        level.phase = CollisionLevelPhase::CellsBound;

        // 0x5c33d3..0x5c3548, only with `dyn`.
        if dynamic {
            let dynamic = dynamic_grid(&grid).ok_or(LoadCollisionError::DynamicGrid)?;
            self.dyn_cells = Some(DynamicCells::new(&dynamic));
            self.dyn_grid = Some(dynamic);
        }
        // 0x5c3554: GrantCoherence (GAME 0x5c2980), the classifier over each
        // cell's references in row-major order.
        if level.permissive_original_data {
            level.sort_permissive_triangle_vertices();
        }
        grant_coherence(level)?;
        if level.permissive_original_data {
            level.sort_permissive_candidates();
        }
        level.phase = CollisionLevelPhase::Coherent;
        Ok(LoadCollisionOutcome::Installed)
    }
}

/// The `dyn` arm's grid: `(int)` truncation of extent / `dyn_cell_size`,
/// an unsigned zero raised to one, then cell sizes divided by the signed
/// counts (FIDIV). Arithmetic is f32 single rounding (x87 PC24).
fn dynamic_grid(level: &CollisionLevelGrid) -> Option<DynamicCollisionGrid> {
    use crate::collision_swept::{div, sub};
    let truncate = |value: f32| -> Option<u32> {
        // (-1, 0) truncates to zero and is raised to one; other negatives
        // would wrap to huge unsigned counts.
        if !(value > -1.0 && value < 2_147_483_648.0) {
            return None;
        }
        let result = value.trunc() as i32;
        crate::native_precision::record_precision(result as f32 != value);
        Some((result as u32).max(1))
    };
    let extent_x = sub(level.max_x, level.min_x).ok()?;
    let extent_z = sub(level.max_z, level.min_z).ok()?;
    let width = truncate(div(extent_x, level.dyn_cell_size).ok()?)?;
    let height = truncate(div(extent_z, level.dyn_cell_size).ok()?)?;
    width.checked_mul(height).filter(|n| *n <= 1 << 24)?;
    Some(DynamicCollisionGrid {
        min_x: level.min_x,
        min_z: level.min_z,
        cell_size_x: div(extent_x, width as i32 as f32).ok()?,
        cell_size_z: div(extent_z, height as i32 as f32).ok()?,
        width,
        height,
    })
}

/// GAME 0x5c2980. Each reference's flags are read first; a skipped face is
/// not read further. A classified face reads its stored normal and its first
/// two corners (the first edge), live, then has its low byte replaced. A
/// stop keeps the faces classified before it.
fn grant_coherence<E>(level: &mut CollisionLevel) -> Result<(), LoadCollisionError<E>> {
    for cell in 0..level.cells.len() {
        for reference in 0..level.cells[cell].references.len() {
            let primitive = match level.cells[cell].references[reference] {
                CellVolume::Primitive(primitive) => primitive,
                CellVolume::Unresolved(_) => {
                    return Err(LoadCollisionError::CellReference { cell, reference })
                }
            };
            if primitive.kind != PrimitiveKind::Triangle {
                let volume = level
                    .volume_slot(primitive)
                    .and_then(|slot| level.volumes.get(slot))
                    .ok_or(LoadCollisionError::CellReference { cell, reference })?;
                if volume.properties & VOLF_SKIP_COHERENCE == 0 {
                    return Err(LoadCollisionError::NonFaceClassification { primitive });
                }
                continue;
            }
            let triangle = primitive.index;
            if level.triangles[triangle].properties & VOLF_SKIP_COHERENCE != 0 {
                continue;
            }
            let stored_plane = level
                .triangle_plane(triangle)
                .ok_or(LoadCollisionError::FaceRecord { triangle })?;
            let corner = |i| {
                level
                    .triangle_vertex(triangle, i)
                    .ok_or(LoadCollisionError::LevelVertexIndex { triangle })
            };
            let (mut a, mut b) = (corner(0)?, corner(1)?);
            let mut stored_plane = stored_plane;
            if level.permissive_original_data {
                a = a.map(sanitize_collision_scalar);
                b = b.map(sanitize_collision_scalar);
                stored_plane = stored_plane.map(sanitize_collision_scalar);
            }
            // The classifier reads only the first edge; the third corner is
            // not dereferenced.
            let mut prepared = PreparedCollisionTriangle {
                properties: level.triangles[triangle].properties,
                vertices: [a, b, b],
                stored_plane,
            };
            if level.permissive_original_data {
                if classify_triangle(&mut prepared).is_err() {
                    level.triangles[triangle].properties = VOLF_DISABLED;
                } else {
                    level.triangles[triangle].properties = prepared.properties;
                }
            } else {
                classify_triangle(&mut prepared)
                    .map_err(|error| LoadCollisionError::Numeric { triangle, error })?;
                level.triangles[triangle].properties = prepared.properties;
            }
        }
    }
    Ok(())
}

#[cfg(test)]
#[path = "game_collision_tests.rs"]
pub(crate) mod tests;

#[cfg(test)]
mod permissive_tests {
    use super::*;
    use crate::collision_query::{
        CollisionLineOutputs, CollisionLineRequest, CollisionTraversalState,
    };
    use std::convert::Infallible;

    fn push_u32(out: &mut Vec<u8>, v: u32) {
        out.extend_from_slice(&v.to_le_bytes());
    }
    fn push_f32(out: &mut Vec<u8>, v: f32) {
        out.extend_from_slice(&v.to_le_bytes());
    }

    struct SingleFrameScene {
        bytes: Vec<u8>,
        buffer: LodVertexBuffer,
    }
    impl CollisionLevelScene for SingleFrameScene {
        type Error = Infallible;
        fn read_source(&mut self, _name: &str) -> Result<Option<Vec<u8>>, Self::Error> {
            Ok(Some(self.bytes.clone()))
        }
        fn find_frame_fast(&mut self, _name: &[u8]) -> Result<Option<FrameKey>, Self::Error> {
            Ok(Some(FrameKey(1)))
        }
        fn frame_type(&mut self, _frame: FrameKey) -> Result<u32, Self::Error> {
            Ok(FRAME_VISUAL)
        }
        fn set_visual_space_world(&mut self, _frame: FrameKey) -> Result<(), Self::Error> {
            Ok(())
        }
        fn lock_lod0_vertices(
            &mut self,
            _frame: FrameKey,
        ) -> Result<Option<LodVertexBuffer>, Self::Error> {
            Ok(Some(self.buffer.clone()))
        }
    }

    fn build_frame_klz(faces: &[(u16, u16, u16, [f32; 4])]) -> Vec<u8> {
        let mut header = Vec::new();
        // 1 link named "mesh\0"
        let link_record_offset = HEADER_BYTES + 4;
        let mut names = Vec::new();
        push_u32(&mut names, KLZF_VISUAL);
        names.extend_from_slice(b"mesh\0");
        while names.len() % 4 != 0 {
            names.push(0);
        }
        let data_offset = link_record_offset + names.len();
        push_u32(&mut header, KLZ_MAGIC);
        push_u32(&mut header, 5);
        push_u32(&mut header, data_offset as u32);
        push_u32(&mut header, 1); // link_count
        push_u32(&mut header, 0);
        push_u32(&mut header, 0);
        assert_eq!(header.len(), HEADER_BYTES);
        push_u32(&mut header, link_record_offset as u32);
        header.extend_from_slice(&names);
        assert_eq!(header.len(), data_offset);

        let mut data = Vec::new();
        push_f32(&mut data, -10.0);
        push_f32(&mut data, -10.0);
        push_f32(&mut data, 10.0);
        push_f32(&mut data, 10.0);
        push_f32(&mut data, 20.0);
        push_f32(&mut data, 20.0);
        push_u32(&mut data, 1); // width
        push_u32(&mut data, 1); // height
        push_f32(&mut data, 20.0);
        push_u32(&mut data, 0);
        push_u32(&mut data, 0);
        push_u32(&mut data, 0);
        push_u32(&mut data, faces.len() as u32); // face_count
        for _ in 0..13 {
            push_u32(&mut data, 0);
        }
        assert_eq!(data.len(), LEVEL_HEADER_BYTES);
        data.resize(data.len() + 20, 0);
        for &(i0, i1, i2, plane) in faces {
            push_u32(&mut data, 0);
            push_u32(&mut data, u32::from(i0)); // link = 0
            push_u32(&mut data, u32::from(i1));
            push_u32(&mut data, u32::from(i2));
            for c in plane {
                push_f32(&mut data, c);
            }
        }
        push_u32(&mut data, 0); // sentinel before cells
        push_u32(&mut data, faces.len() as u32);
        push_u32(&mut data, 0);
        push_u32(&mut data, 0);
        push_f32(&mut data, 10.0);
        for idx in 0..faces.len() {
            push_u32(
                &mut data,
                (u32::from(PrimitiveKind::Triangle.tag()) << 24) | (idx as u32 * 32),
            );
        }
        let pad = faces.len() + ((4 - (faces.len() & 3)) & 3);
        data.resize(data.len() + pad, 0);
        header.extend_from_slice(&data);
        header
    }

    #[test]
    fn permissive_load_collision_sanitizes_and_skips_numeric_degenerate_triangles() {
        let verts = StandaloneLodVertices::new(vec![
            [0.0, 0.0, 0.0],
            [0.0, 0.0, 4.0],
            [4.0, 0.0, 0.0],
            // Huge coordinates whose squared edge distance overflows 2^40 in load_triangle
            [1e9, 0.0, 0.0],
            [-1e9, 0.0, 0.0],
            [0.0, f32::from_bits(1), 1e9],
        ]);
        let bytes = build_frame_klz(&[
            (0, 1, 2, [0.0, -1.0, 0.0, 0.0]),
            (3, 4, 5, [0.0, -1.0, 0.0, 0.0]),
        ]);
        let mut strict = GameCollision::default();
        assert!(!strict.permissive_original_data());
        let mut scene = SingleFrameScene {
            bytes: bytes.clone(),
            buffer: verts.view(),
        };
        assert!(matches!(
            strict.load_collision("tree.klz", false, &mut scene),
            Err(LoadCollisionError::Numeric { triangle: 1, .. })
        ));

        let mut perm = GameCollision::default();
        perm.set_permissive_original_data(true);
        assert!(perm.permissive_original_data());
        let mut scene = SingleFrameScene {
            bytes,
            buffer: verts.view(),
        };
        assert_eq!(
            perm.load_collision("tree.klz", false, &mut scene),
            Ok(LoadCollisionOutcome::Installed)
        );
        assert_eq!(perm.level().unwrap().triangles[1].properties, VOLF_DISABLED);
    }

    #[test]
    fn permissive_test_line_v_handles_unsorted_vertices_and_candidates() {
        // Two triangles whose vertices and candidate order are reversed in X,
        // plus a subnormal component.
        let verts = StandaloneLodVertices::new(vec![
            // Triangle 0 (higher X): unsorted vertices x = 6, 4, 5
            [6.0, 0.0, 0.0],
            [4.0, 0.0, 4.0],
            [5.0, f32::from_bits(1), 0.0],
            // Triangle 1 (lower X): unsorted vertices x = 3, 0, 0
            [3.0, 0.0, 0.0],
            [0.0, 0.0, 3.0],
            [0.0, 0.0, 0.0],
        ]);
        let bytes = build_frame_klz(&[
            (0, 1, 2, [0.0, -1.0, 0.0, 0.0]),
            (3, 4, 5, [0.0, -1.0, 0.0, 0.0]),
        ]);
        let request = CollisionLineRequest {
            origin: [0.5, 2.0, 0.5],
            delta: [0.0, -4.0, 0.0],
            selector: -1,
            reject_mask: 0,
        };

        // Strict mode fails (subnormal during load, or UnsortedVertices/UnsortedCandidates).
        let mut strict = GameCollision::default();
        let mut scene = SingleFrameScene {
            bytes: bytes.clone(),
            buffer: verts.view(),
        };
        assert!(strict
            .load_collision("tree.klz", false, &mut scene)
            .is_err());

        // Permissive mode loads, sorts vertices & candidates, and hits Triangle 1 at t = 0.5.
        let mut perm = GameCollision::default();
        perm.set_permissive_original_data(true);
        let mut scene = SingleFrameScene {
            bytes,
            buffer: verts.view(),
        };
        assert_eq!(
            perm.load_collision("tree.klz", false, &mut scene),
            Ok(LoadCollisionOutcome::Installed)
        );
        let mut outputs = CollisionLineOutputs::default();
        let mut traversal = CollisionTraversalState::default();
        let hit = perm
            .test_line_v(
                &request,
                &mut outputs,
                &mut traversal,
                &mut NoDynamicCollisionResolver,
            )
            .unwrap()
            .expect("expected floor hit");
        assert_eq!(
            hit.target,
            SessionLineHitTarget::Static(PrimitiveId {
                kind: PrimitiveKind::Triangle,
                index: 1,
            })
        );
        assert!((hit.fraction - 0.5).abs() < 1e-6);
    }
}
