#![forbid(unsafe_code)]
//! LS3DF Remaining I3D Frame/Visual Ops Part 1 (`LS3DF.dll`), ported from `mafia-re`.
//!
//! Covers all 31 assigned `LS3DF.dll` functions from Wave 12 slice 77:
//! - `0x5290` (`0x10005290`) `I3D_area::scalar deleting destructor` -> [`I3dArea::scalar_deleting_destructor`]
//! - `0x5d20` (`0x10005d20`) `C_list<I3D_sound *>::remove` -> [`SoundPtrList::remove`]
//! - `0x5df0` (`0x10005df0`) `I3D_billboard::scalar deleting destructor` -> [`I3dBillboard::scalar_deleting_destructor`]
//! - `0x9610` (`0x10009610`) `I3D_lensflare::scalar deleting destructor` -> [`I3dLensflare::scalar_deleting_destructor`]
//! - `0xaf20` (`0x1000af20`) `C_list<GLOW_STRUCT>::reserve` -> [`GlowList::reserve`]
//! - `0xb250` (`0x1000b250`) `I3D_camera::scalar deleting destructor` -> [`I3dCamera::scalar_deleting_destructor`]
//! - `0x1a240` (`0x1001a240`) `I3D_dummy::scalar deleting destructor` -> [`I3dDummy::scalar_deleting_destructor`]
//! - `0x1a980` (`0x1001a980`) `I3D_frame::scalar deleting destructor` -> [`I3dFrame::scalar_deleting_destructor`]
//! - `0x1edc0` (`0x1001edc0`) `I3D_joint::scalar deleting destructor` -> [`I3dJoint::scalar_deleting_destructor`]
//! - `0x1efa0` (`0x1001efa0`) `I3D_landpatch::scalar deleting destructor` -> [`I3dLandpatch::scalar_deleting_destructor`]
//! - `0x1fca0` (`0x1001fca0`) `I3D_landscape::scalar deleting destructor` -> [`I3dLandscape::scalar_deleting_destructor`]
//! - `0x20740` (`0x10020740`) `I3D_light::scalar deleting destructor` -> [`I3dLight::scalar_deleting_destructor`]
//! - `0x215e0` (`0x100215e0`) `I3D_lit_object::scalar deleting destructor` -> [`I3dLitObject::scalar_deleting_destructor`]
//! - `0x29f60` (`0x10029f60`) `litLod::scalar deleting destructor` -> [`LitLod::scalar_deleting_destructor`]
//! - `0x2acc0` (`0x1002acc0`) `I3D_material::GetAlpha` -> [`I3dMaterial::get_alpha`]
//! - `0x2acd0` (`0x1002acd0`) `I3D_face_group::GetMaterial` -> [`I3dFaceGroup::get_material`]
//! - `0x2ace0` (`0x1002ace0`) `I3D_face_group::NumFaces` -> [`I3dFaceGroup::num_faces`]
//! - `0x2acf0` (`0x1002acf0`) `I3D_face_group::GetNext` -> [`I3dFaceGroup::get_next`]
//! - `0x2ad50` (`0x1002ad50`) `C_list<VERTEX_STRUCT>::push_back` -> [`VertexList::push_back`]
//! - `0x2add0` (`0x1002add0`) `C_list<VERTEX_STRUCT>::operator[]` -> [`VertexList::at`]
//! - `0x2b430` (`0x1002b430`) `I3D_anim_material::scalar deleting destructor` -> [`I3dAnimMaterial::scalar_deleting_destructor`]
//! - `0x318f0` (`0x100318f0`) `I3D_mirror::scalar deleting destructor` -> [`I3dMirror::scalar_deleting_destructor`]
//! - `0x33460` (`0x10033460`) `I3D_model::scalar deleting destructor` -> [`I3dModel::scalar_deleting_destructor`]
//! - `0x34350` (`0x10034350`) `C_list<I3D_sound *>::~C_list<I3D_sound *>` -> [`SoundPtrList::destroy`]
//! - `0x34e90` (`0x10034e90`) `I3D_morph::scalar deleting destructor` -> [`I3dMorph::scalar_deleting_destructor`]
//! - `0x36820` (`0x10036820`) `I3D_object::scalar deleting destructor` -> [`I3dObject::scalar_deleting_destructor`]
//! - `0x3a500` (`0x1003a500`) `I3D_occluder::scalar deleting destructor` -> [`I3dOccluder::scalar_deleting_destructor`]
//! - `0x3cae0` (`0x1003cae0`) `XSBTree<TRISIDE2>::~XSBTree<TRISIDE2>` -> [`TriSideTree::destroy`]
//! - `0x3caf0` (`0x1003caf0`) `XSBTree<TRISIDE2>::Add_r` -> [`TriSideTree::add_r`]
//! - `0x3cc80` (`0x1003cc80`) `I3D_part_renderer::scalar deleting destructor` -> [`I3dPartRenderer::scalar_deleting_destructor`]
//! - `0x3df00` (`0x1003df00`) `I3D_emitor::scalar deleting destructor` -> [`I3dEmitor::scalar_deleting_destructor`]

use std::collections::{BTreeMap, BTreeSet};

// ---------------------------------------------------------------------------
// Constants (`ls3df.h`, `I3d_common.h`, `I3d_mesh.h`, `I3d_lit_object.h`,
// `I3d_morph.h`, `lightmap.h`, `I3d_landscape.h`, `I3d_billboard.h`)
// ---------------------------------------------------------------------------

/// MSVC scalar deleting destructor flag bit 0: free object storage after dtor.
pub const SCALAR_DELETE_FREE: u32 = 0x1;

/// Maximum safe element capacity for `C_list` reservations (defensive cap).
pub const MAX_CLIST_CAPACITY: usize = 1_048_576;

/// Maximum safe node capacity for `XSBTree<TRISIDE2>` (u16 range).
pub const MAX_XSBTREE_NODES: usize = u16::MAX as usize;

/// `I3D_MAX_LODS` (`I3d_mesh.h:6`).
pub const I3D_MAX_LODS: usize = 10;

/// `I3D_MAX_LIT_LEVELS` (`I3d_lit_object.h:114`).
pub const I3D_MAX_LIT_LEVELS: usize = 6;

/// `LM_SINGLE_COLOR_SIZE` (`lightmap.h:24`): 3x3 single-color lightmap rect.
pub const LM_SINGLE_COLOR_SIZE: i16 = 3;

/// `NUM_PATCHES_PER_SIDE` (`I3d_landscape.h:12`).
pub const NUM_PATCHES_PER_SIDE: usize = 16;

/// Default `C_list<T>::grow_size` for 4-byte pointers (`128 / 4 = 32`).
pub const CLIST_GROW_PTR: i32 = 32;

/// Default `C_list<GLOW_STRUCT>::grow_size` (`128 / 8 = 16`).
pub const CLIST_GROW_GLOW: i32 = 16;

/// Default `C_list<VERTEX_STRUCT>::grow_size` (`128 / 44 = 2`).
pub const CLIST_GROW_VERTEX: i32 = 2;

/// `I3D_frame::m_FrmFlags` bit flags (`I3d_common.h:265-294`).
pub const FRMFLAGS_ON: u32 = 0x1;
pub const FRMFLAGS_ROT_VALID: u32 = 0x4;
pub const FRMFLAGS_QUAT_VALID: u32 = 0x8;
pub const FRMFLAGS_MAT_VALID: u32 = 0x10;
pub const FRMFLAGS_WMAT_VALID: u32 = 0x20;
pub const FRMFLAGS_HR_BOUND_VALID: u32 = 0x40;
pub const FRMFLAGS_HR_BOUND_W_VALID: u32 = 0x100;
pub const FRMFLAGS_TARGET: u32 = 0x4000;
pub const FRMFLAGS_SHADOW: u32 = 0x8000;
pub const FRMFLAGS_HR_AREAS: u32 = 0x40000;
pub const FRMFLAGS_HR_OCCLUDERS: u32 = 0x100000;
pub const FRMFLAGS_TICK: u32 = 0x400000;
pub const FRMFLAGS_NO_CULL: u32 = 0x8000000;
pub const FRMFLAGS_FFTREE: u32 = 0x20000000;
pub const FRMFLAGS_UPDATE: u32 = 0x40000000;
pub const FRMFLAGS_WEATHER: u32 = 0x80000000;

/// `I3D_visual::vis_flags` bit flags (`I3d_visual.h:29-56`).
pub const VISF_SHADOW: u32 = 0x200;
pub const VISF_OBJECT: u32 = 0x800;
pub const VISF_PROJECTOR: u32 = 0x2000;

/// `morphBase::m_Flags` bit flags (`I3d_morph.h:54-56`).
pub const MORPHF_DIRTY: u32 = 0x1;
pub const MORPHF_LOADED: u32 = 0x2;
pub const MORPHF_NO_IMAGE: u32 = 0x4;

/// `I3D_material::flags` bit flags (`I3d_material.h:7-30`).
pub const MATF_ENVMAP_SCALE_DEFAULT: u32 = 0x1;
pub const MATF_ANIMATED: u32 = 0x4000000;

/// `S_lit_level::mode` (`I3d_lit_object.h:110-112`).
pub const LITMODE_VERTEX: u32 = 0x1;
pub const LITMODE_LIGHTMAP: u32 = 0x2;

/// `I3D_billboard` defaults (`I3d_billboard.h:7-16`).
pub const BBAXIS_Z: u32 = 2;
pub const BBMODE_FACE: i32 = 0;

/// `I3D_FRAME_TYPE` (`I3d_common.h:66-86`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum I3dFrameType {
    #[default]
    Null = 0,
    Visual = 1,
    Light = 2,
    Camera = 3,
    Sound = 4,
    Sector = 5,
    Dummy = 6,
    Target = 7,
    User = 8,
    Model = 9,
    Joint = 10,
    Volume = 11,
    Occluder = 12,
    Scene = 13,
    Area = 14,
    Shadow = 15,
    Landscape = 16,
    Emitor = 17,
}

/// `I3D_VISUAL_TYPE` four-character codes (`I3d_common.h:89-103`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum I3dVisualType {
    #[default]
    Object = 0x5f4a_424f,
    LitObject = 0x5041_4d4c,
    Billboard = 0x4452_4242,
    Singlemesh = 0x4d47_4e53,
    Lensf = 0x534e_454c,
    Morph = 0x4850_524d,
    Singlemorph = 0x524d_4d53,
    Projector = 0x4a4f_5250,
    PartBase = 0x4254_5250,
    PartElement = 0x4554_5250,
    Landpatch = 0x5044_4e4c,
    Mirror = 0x5252_494d,
    Shadow = 0x0044_4853,
}

/// Strongly typed handles replacing raw engine pointers.
pub type FrameId = u32;
pub type SceneId = u32;
pub type SectorId = u32;
pub type SoundId = u32;
pub type MaterialId = u32;
pub type TextureId = u32;
pub type MeshId = u32;
pub type MeshLevelId = u32;
pub type FaceGroupId = u32;
pub type MorphDefId = u32;
pub type SharedNameId = u32;
pub type BufferBlockId = u32;

/// 2D vector (`S_vector2`, `I3d_math.h:17-18`).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Vec2 {
    pub x: f32,
    pub y: f32,
}

impl Vec2 {
    pub const fn new(x: f32, y: f32) -> Self {
        Self { x, y }
    }
}

/// 3D vector (`S_vector`, `I3d_math.h:66-67`).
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
}

/// Plane (`S_plane`, `I3d_math.h`).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Plane {
    pub normal: Vec3,
    pub d: f32,
}

/// Triangle face indices (`I3D_triface`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct TriFace {
    pub v0: u16,
    pub v1: u16,
    pub v2: u16,
}

/// Texture coordinates (`I3D_text_coor`, `I3d_common.h:243-245`).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct TexCoord {
    pub u: f32,
    pub v: f32,
}

/// Vertex buffer allocation block (`COMPLETE_VB_STRUCT`, `I3d_common.h:51-55`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct CompleteVbStruct {
    pub buffer_id: Option<BufferBlockId>,
    pub vb_id: Option<BufferBlockId>,
    pub base: i32,
}

/// Index buffer allocation block (`COMPLETE_IB_STRUCT`, `I3d_common.h:40-44`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct CompleteIbStruct {
    pub buffer_id: Option<BufferBlockId>,
    pub ib_id: Option<BufferBlockId>,
    pub base: i32,
}

/// Outcome returned by every MSVC `scalar deleting destructor`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScalarDeleteResult {
    /// Whether `(flags & SCALAR_DELETE_FREE) != 0` freed the object's allocation.
    pub freed: bool,
    /// Kind of object destroyed.
    pub kind: &'static str,
    /// Object identifier (frame ID, material ID, or lod ID).
    pub object_id: u32,
}

// ---------------------------------------------------------------------------
// Generic `C_list<T>` (`ls3df/ls3df.h:98-327`) + Assigned Instantiations
// ---------------------------------------------------------------------------

/// Behavioral port of LS3DF's `C_list<T>` (`ls3df/ls3df.h:98-327`).
///
/// Tracks `used_size`, `res_size`, and `grow_size` identically to the original
/// engine container while enforcing safe capacity bounds and index validation.
#[derive(Debug, Clone, PartialEq)]
pub struct CList<T> {
    items: Vec<T>,
    res_size: i32,
    used_size: i32,
    grow_size: i32,
}

impl<T: Clone + Default> CList<T> {
    /// Creates an empty list with the given positive `grow_size`.
    pub fn with_grow_size(grow_size: i32) -> Self {
        Self {
            items: Vec::new(),
            res_size: 0,
            used_size: 0,
            grow_size: grow_size.max(1),
        }
    }

    /// Number of active elements (`C_list<T>::size`).
    pub fn size(&self) -> i32 {
        self.used_size
    }

    /// Current reserved element count (`res_size`).
    pub fn reserved(&self) -> i32 {
        self.res_size
    }

    /// Configured growth increment (`grow_size`).
    pub fn grow_size(&self) -> i32 {
        self.grow_size
    }

    /// Whether the list has no active elements.
    pub fn is_empty(&self) -> bool {
        self.used_size <= 0
    }

    /// Active elements as a slice.
    pub fn as_slice(&self) -> &[T] {
        let len = usize::try_from(self.used_size)
            .unwrap_or(0)
            .min(self.items.len());
        &self.items[..len]
    }

    /// `C_list<T>::reset`: empties the list while keeping its allocation.
    pub fn reset(&mut self) {
        self.used_size = 0;
    }

    /// `C_list<T>::clear` / `C_list<T>::~C_list`: frees storage and resets sizes.
    ///
    /// Returns `true` if a non-empty backing array was freed.
    pub fn clear(&mut self) -> bool {
        let had_buffer = self.res_size > 0 || !self.items.is_empty();
        self.items.clear();
        self.items.shrink_to_fit();
        self.used_size = 0;
        self.res_size = 0;
        had_buffer
    }

    /// `C_list<T>::reserve` (`ls3df/ls3df.h:185-197`).
    ///
    /// Clamps `n` up to `used_size`, returns early if `res_size >= n`, and
    /// atomically stages a new backing vector capped by `MAX_CLIST_CAPACITY`.
    pub fn reserve(&mut self, mut n: i32) -> bool {
        if n < self.used_size {
            n = self.used_size;
        }
        if self.res_size >= n {
            return true;
        }
        let Ok(target_cap) = usize::try_from(n) else {
            return false;
        };
        if target_cap > MAX_CLIST_CAPACITY {
            return false;
        }
        let mut staged = Vec::new();
        if staged.try_reserve_exact(target_cap).is_err() {
            return false;
        }
        let active = usize::try_from(self.used_size)
            .unwrap_or(0)
            .min(self.items.len());
        for i in 0..active {
            staged.push(self.items[i].clone());
        }
        staged.resize(target_cap, T::default());
        self.items = staged;
        self.res_size = n;
        true
    }

    /// `C_list<T>::push_back(const T &v)` (`ls3df/ls3df.h:225-236`).
    pub fn push_back(&mut self, value: T) -> bool {
        if self.used_size >= self.res_size {
            let step = self.grow_size.max(1);
            let Some(next_res) = self.res_size.checked_add(step) else {
                return false;
            };
            if !self.reserve(next_res) {
                return false;
            }
        }
        let Ok(idx) = usize::try_from(self.used_size) else {
            return false;
        };
        if idx >= self.items.len() {
            return false;
        }
        self.items[idx] = value;
        self.used_size = self.used_size.saturating_add(1);
        true
    }

    /// Bounds-checked `C_list<T>::operator[]` (`ls3df/ls3df.h:145-153`).
    pub fn get(&self, index: i32) -> Option<&T> {
        if index < 0 || index >= self.used_size {
            return None;
        }
        let idx = usize::try_from(index).ok()?;
        self.items.get(idx)
    }

    /// Mutable bounds-checked `C_list<T>::operator[]` (`ls3df/ls3df.h:145-148`).
    pub fn get_mut(&mut self, index: i32) -> Option<&mut T> {
        if index < 0 || index >= self.used_size {
            return None;
        }
        let idx = usize::try_from(index).ok()?;
        self.items.get_mut(idx)
    }

    /// `C_list<T>::find` (`ls3df/ls3df.h:174-182`).
    pub fn find(&self, value: &T) -> bool
    where
        T: PartialEq,
    {
        self.as_slice().iter().any(|item| item == value)
    }

    /// `C_list<T>::remove` (`ls3df/ls3df.h:305-326`).
    ///
    /// Removes the first element equal to `value` by moving the last active
    /// element into its slot (swap-remove) and returns `true` if found.
    pub fn remove(&mut self, value: &T) -> bool
    where
        T: PartialEq,
    {
        if self.used_size <= 0 {
            return false;
        }
        let active = usize::try_from(self.used_size)
            .unwrap_or(0)
            .min(self.items.len());
        if active == 0 {
            self.used_size = 0;
            return false;
        }
        if active == 1 {
            if &self.items[0] != value {
                return false;
            }
            self.used_size = 0;
            return true;
        }
        let last = active - 1;
        for i in 0..last {
            if &self.items[i] == value {
                let replacement = self.items[last].clone();
                self.items[i] = replacement;
                self.used_size = i32::try_from(last).unwrap_or(0);
                return true;
            }
        }
        if &self.items[last] != value {
            return false;
        }
        self.used_size = i32::try_from(last).unwrap_or(0);
        true
    }
}

/// `C_list<I3D_sound *>` (`ls3df/I3D/frames/I3d_area.cpp`, `I3d_model.cpp`, `ls3df.h`).
#[derive(Debug, Clone, PartialEq)]
pub struct SoundPtrList {
    inner: CList<SoundId>,
}

impl Default for SoundPtrList {
    fn default() -> Self {
        Self::new()
    }
}

impl SoundPtrList {
    pub fn new() -> Self {
        Self {
            inner: CList::with_grow_size(CLIST_GROW_PTR),
        }
    }

    pub fn push_back(&mut self, sound: SoundId) -> bool {
        self.inner.push_back(sound)
    }

    pub fn find(&self, sound: SoundId) -> bool {
        self.inner.find(&sound)
    }

    pub fn size(&self) -> i32 {
        self.inner.size()
    }

    pub fn reserved(&self) -> i32 {
        self.inner.reserved()
    }

    pub fn is_empty(&self) -> bool {
        self.inner.is_empty()
    }

    pub fn get(&self, index: i32) -> Option<SoundId> {
        self.inner.get(index).copied()
    }

    pub fn as_slice(&self) -> &[SoundId] {
        self.inner.as_slice()
    }

    /// `0x5d20` (`0x10005d20`) `C_list<I3D_sound *>::remove` (`I3d_area.cpp` / `ls3df.h:305-326`).
    pub fn remove(&mut self, sound: SoundId) -> bool {
        self.inner.remove(&sound)
    }

    /// `0x34350` (`0x10034350`) `C_list<I3D_sound *>::~C_list<I3D_sound *>` (`I3d_model.cpp` / `ls3df.h:120-143`).
    pub fn destroy(&mut self) -> bool {
        self.inner.clear()
    }
}

/// A lens flare glow (`GLOW_STRUCT`, `ls3df/I3D/visuals/I3d_billboard.h:70-73`).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct GlowStruct {
    /// Position along the line from the light through screen center.
    pub pos: f32,
    /// Optional material handle (`I3D_material *`).
    pub mat: Option<MaterialId>,
}

/// `C_list<GLOW_STRUCT>` (`ls3df/I3D/visuals/I3d_billboard.h:112, 152-154`).
#[derive(Debug, Clone, PartialEq)]
pub struct GlowList {
    inner: CList<GlowStruct>,
}

impl Default for GlowList {
    fn default() -> Self {
        Self::new()
    }
}

impl GlowList {
    pub fn new() -> Self {
        Self {
            inner: CList::with_grow_size(CLIST_GROW_GLOW),
        }
    }

    pub fn push_back(&mut self, glow: GlowStruct) -> bool {
        self.inner.push_back(glow)
    }

    pub fn size(&self) -> i32 {
        self.inner.size()
    }

    pub fn reserved(&self) -> i32 {
        self.inner.reserved()
    }

    pub fn as_slice(&self) -> &[GlowStruct] {
        self.inner.as_slice()
    }

    pub fn clear(&mut self) -> bool {
        self.inner.clear()
    }

    /// `0xaf20` (`0x1000af20`) `C_list<GLOW_STRUCT>::reserve` (`I3d_billboard.h:152-154`, `ls3df.h:185-197`).
    pub fn reserve(&mut self, n: i32) -> bool {
        self.inner.reserve(n)
    }
}

/// Lighting vertex (`VERTEX_STRUCT`, `ls3df/I3D/visuals/I3d_lit_object.cpp:241-248`).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct VertexStruct {
    pub pos: Vec3,
    pub uv: Vec2,
    pub lit_uv: Vec2,
    pub done: bool,
    pub index: u16,
    pub normal: Vec3,
}

/// `C_list<VERTEX_STRUCT>` (`ls3df/I3D/visuals/I3d_lit_object.cpp`, `I3d_lit_object.h:192-198`).
#[derive(Debug, Clone, PartialEq)]
pub struct VertexList {
    inner: CList<VertexStruct>,
}

impl Default for VertexList {
    fn default() -> Self {
        Self::new()
    }
}

impl VertexList {
    pub fn new() -> Self {
        Self {
            inner: CList::with_grow_size(CLIST_GROW_VERTEX),
        }
    }

    pub fn size(&self) -> i32 {
        self.inner.size()
    }

    pub fn reserved(&self) -> i32 {
        self.inner.reserved()
    }

    pub fn reserve(&mut self, n: i32) -> bool {
        self.inner.reserve(n)
    }

    pub fn clear(&mut self) -> bool {
        self.inner.clear()
    }

    /// `0x2ad50` (`0x1002ad50`) `C_list<VERTEX_STRUCT>::push_back` (`I3d_lit_object.cpp`, `ls3df.h:225-236`).
    pub fn push_back(&mut self, v: VertexStruct) -> bool {
        self.inner.push_back(v)
    }

    /// `0x2add0` (`0x1002add0`) `C_list<VERTEX_STRUCT>::operator[]` (`I3d_lit_object.cpp`, `ls3df.h:145-153`).
    pub fn at(&self, index: i32) -> Option<&VertexStruct> {
        self.inner.get(index)
    }

    /// Mutable counterpart to [`VertexList::at`].
    pub fn at_mut(&mut self, index: i32) -> Option<&mut VertexStruct> {
        self.inner.get_mut(index)
    }
}

// ---------------------------------------------------------------------------
// `I3D_material` & `I3D_face_group` Accessors (`I3d_material.h`, `I3d_mesh.h`)
// ---------------------------------------------------------------------------

/// Material (`I3D_material`, `ls3df/I3D/mesh/I3d_material.h:53-147`).
#[derive(Debug, Clone, PartialEq)]
pub struct I3dMaterial {
    pub id: MaterialId,
    pub ref_count: i32,
    pub flags: u32,
    pub texture: Option<TextureId>,
    pub env_texture: Option<TextureId>,
    pub ambient: Vec3,
    pub diffuse: Vec3,
    pub emissive: Vec3,
    pub alpha: f32,
    pub env_alpha: f32,
}

impl Default for I3dMaterial {
    fn default() -> Self {
        Self::new(0)
    }
}

impl I3dMaterial {
    /// Mirrors `I3D_material::I3D_material()` (`I3d_material.cpp:30-40`).
    pub fn new(id: MaterialId) -> Self {
        Self {
            id,
            ref_count: 1,
            flags: MATF_ENVMAP_SCALE_DEFAULT,
            texture: None,
            env_texture: None,
            ambient: Vec3::new(1.0, 1.0, 1.0),
            diffuse: Vec3::new(1.0, 1.0, 1.0),
            emissive: Vec3::new(0.0, 0.0, 0.0),
            alpha: 1.0,
            env_alpha: 1.0,
        }
    }

    /// `0x2acc0` (`0x1002acc0`) `I3D_material::GetAlpha` (`I3d_lit_object.cpp` / `I3d_material.h:129-132`).
    pub fn get_alpha(&self) -> f32 {
        self.alpha
    }

    /// Mirrors `I3D_material::~I3D_material()` (`I3d_material.cpp:44-50`).
    pub fn run_destructor(&mut self, ctx: &mut SceneCleanupContext) {
        if let Some(tex) = self.texture.take() {
            ctx.release_texture(tex);
        }
        if let Some(env_tex) = self.env_texture.take() {
            ctx.release_texture(env_tex);
        }
    }
}

/// Face group (`I3D_face_group`, `ls3df/I3D/mesh/I3d_mesh.h:38-83`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct I3dFaceGroup {
    pub id: FaceGroupId,
    pub material: Option<MaterialId>,
    pub num_faces: i32,
    pub next: Option<FaceGroupId>,
    pub ib: CompleteIbStruct,
}

impl I3dFaceGroup {
    pub fn new(
        id: FaceGroupId,
        material: Option<MaterialId>,
        num_faces: i32,
        next: Option<FaceGroupId>,
    ) -> Self {
        Self {
            id,
            material,
            num_faces,
            next,
            ib: CompleteIbStruct::default(),
        }
    }

    /// `0x2acd0` (`0x1002acd0`) `I3D_face_group::GetMaterial` (`I3d_mesh.h:65-68`).
    pub fn get_material(&self) -> Option<MaterialId> {
        self.material
    }

    /// `0x2ace0` (`0x1002ace0`) `I3D_face_group::NumFaces` (`I3d_mesh.h:72-75`).
    pub fn num_faces(&self) -> i32 {
        self.num_faces
    }

    /// `0x2acf0` (`0x1002acf0`) `I3D_face_group::GetNext` (`I3d_lit_object.cpp` / `I3d_mesh.h:79-82`).
    pub fn get_next(&self) -> Option<FaceGroupId> {
        self.next
    }
}

// ---------------------------------------------------------------------------
// `XSBTree<TRISIDE2>` (`ls3df/I3D/frames/XSBTree.h`, `I3d_occluder.cpp:22-26`)
// ---------------------------------------------------------------------------

/// Edge of a face (`TRISIDE2`, `I3d_occluder.cpp:22-26`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct TriSide2 {
    /// Edge vertex pair packed with smaller vertex index in high 16 bits.
    pub key: u32,
    /// Face index.
    pub face: u16,
    /// Edge side index within the face (`0..=2`).
    pub side: u16,
}

impl TriSide2 {
    /// Packs an undirected edge `(v0, v1)` matching `I3D_occluder::Build`.
    pub const fn from_edge(v0: u16, v1: u16, face: u16, side: u16) -> Self {
        let (lo, hi) = if v0 < v1 { (v0, v1) } else { (v1, v0) };
        Self {
            key: ((lo as u32) << 16) | (hi as u32),
            face,
            side,
        }
    }
}

/// Node in `XSBTree<TRISIDE2>` (`XSBTree.h:10-14`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct TriSideTreeNode {
    pub data: TriSide2,
    pub left: Option<usize>,
    pub right: Option<usize>,
    /// Index of the next node in the circular ring of equal keys.
    pub next: usize,
}

/// Arena-backed BST with circular equal-key rings (`XSBTree<TRISIDE2>`, `XSBTree.h:7-117`).
#[derive(Debug, Clone, PartialEq)]
pub struct TriSideTree {
    nodes: Vec<TriSideTreeNode>,
    used: usize,
    capacity: usize,
    pub ok: bool,
    pub tmp: TriSide2,
}

impl TriSideTree {
    /// Mirrors `XSBTree<TRISIDE2>::XSBTree(ushort n)` (`XSBTree.h:25-34`).
    pub fn new(capacity: u16) -> Self {
        let cap = (capacity as usize).min(MAX_XSBTREE_NODES);
        let mut nodes = Vec::new();
        let ok = if cap == 0 {
            true
        } else if nodes.try_reserve_exact(cap).is_ok() {
            nodes.resize(cap, TriSideTreeNode::default());
            true
        } else {
            false
        };
        Self {
            nodes,
            used: 0,
            capacity: if ok { cap } else { 0 },
            ok,
            tmp: TriSide2::default(),
        }
    }

    /// Number of inserted nodes (`XSBTree::NumNodes`).
    pub fn num_nodes(&self) -> usize {
        self.used
    }

    /// Total arena capacity.
    pub fn capacity(&self) -> usize {
        self.capacity
    }

    /// Read a node by index.
    pub fn node(&self, index: usize) -> Option<&TriSideTreeNode> {
        if index < self.used {
            self.nodes.get(index)
        } else {
            None
        }
    }

    /// Mirrors `XSBTree<TRISIDE2>::Add(const T &t)` (`XSBTree.h:43-55`).
    pub fn add(&mut self, value: TriSide2) -> Option<usize> {
        if !self.ok || self.used >= self.capacity {
            return None;
        }
        if self.used == 0 {
            self.nodes[0] = TriSideTreeNode {
                data: value,
                left: None,
                right: None,
                next: 0,
            };
            self.used = 1;
            return None;
        }
        self.tmp = value;
        self.add_r(0)
    }

    /// `0x3caf0` (`0x1003caf0`) `XSBTree<TRISIDE2>::Add_r` (`XSBTree.h:78-117`).
    ///
    /// Inserts `self.tmp` into the subtree rooted at `start_node`. When a node
    /// with an equal key is found, appends the new node to its circular `next`
    /// ring (setting `left = Some(0)` matching `free->left = root`) and returns
    /// `Some(existing_node_index)`. Otherwise links a new leaf and returns `None`.
    pub fn add_r(&mut self, start_node: usize) -> Option<usize> {
        if !self.ok || self.used == 0 || self.used >= self.capacity || start_node >= self.used {
            return None;
        }
        let mut cur = start_node;
        let max_steps = self.used;
        for _ in 0..=max_steps {
            if cur >= self.used {
                return None;
            }
            let cur_key = self.nodes[cur].data.key;
            if self.tmp.key == cur_key {
                let mut p = cur;
                let mut found_tail = false;
                for _ in 0..max_steps {
                    let next_idx = self.nodes[p].next;
                    if next_idx == cur {
                        found_tail = true;
                        break;
                    }
                    if next_idx >= self.used {
                        return None;
                    }
                    p = next_idx;
                }
                if !found_tail {
                    return None;
                }
                let free_idx = self.used;
                self.nodes[p].next = free_idx;
                self.nodes[free_idx] = TriSideTreeNode {
                    data: self.tmp,
                    left: Some(0),
                    right: None,
                    next: cur,
                };
                self.used += 1;
                return Some(cur);
            }
            if self.tmp.key < cur_key {
                match self.nodes[cur].left {
                    None => {
                        let free_idx = self.used;
                        self.nodes[cur].left = Some(free_idx);
                        self.nodes[free_idx] = TriSideTreeNode {
                            data: self.tmp,
                            left: None,
                            right: None,
                            next: free_idx,
                        };
                        self.used += 1;
                        return None;
                    }
                    Some(left_idx) => cur = left_idx,
                }
            } else {
                match self.nodes[cur].right {
                    None => {
                        let free_idx = self.used;
                        self.nodes[cur].right = Some(free_idx);
                        self.nodes[free_idx] = TriSideTreeNode {
                            data: self.tmp,
                            left: None,
                            right: None,
                            next: free_idx,
                        };
                        self.used += 1;
                        return None;
                    }
                    Some(right_idx) => cur = right_idx,
                }
            }
        }
        None
    }

    /// `0x3cae0` (`0x1003cae0`) `XSBTree<TRISIDE2>::~XSBTree<TRISIDE2>` (`XSBTree.h:36-40`).
    ///
    /// Frees the allocated node block and resets tree state. Returns `true` if
    /// a non-empty block was freed.
    pub fn destroy(&mut self) -> bool {
        let had_block = !self.nodes.is_empty() || self.capacity > 0;
        self.nodes.clear();
        self.nodes.shrink_to_fit();
        self.used = 0;
        self.capacity = 0;
        self.ok = false;
        had_block
    }
}

// ---------------------------------------------------------------------------
// Engine Cleanup Environment (`SceneCleanupContext`)
// ---------------------------------------------------------------------------

/// Entry in a circular doubly-linked scene ring (used by `I3D_area` and `I3D_occluder`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RingLinks {
    pub prev: FrameId,
    pub next: FrameId,
}

/// Circular doubly-linked ring of frames inside an `I3D_scene`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SceneRing {
    pub head: Option<FrameId>,
    pub links: BTreeMap<FrameId, RingLinks>,
    pub count: i32,
    pub changed: bool,
    pub added: bool,
}

impl SceneRing {
    /// Inserts `id` into the ring matching `AddToRemoveFromSceneRing`.
    pub fn insert(&mut self, id: FrameId) {
        if self.links.contains_key(&id) {
            return;
        }
        match self.head {
            None => {
                self.links.insert(id, RingLinks { prev: id, next: id });
                self.head = Some(id);
            }
            Some(head_id) => {
                let tail_id = self.links.get(&head_id).map(|l| l.prev).unwrap_or(head_id);
                if let Some(tail) = self.links.get_mut(&tail_id) {
                    tail.next = id;
                }
                if let Some(head) = self.links.get_mut(&head_id) {
                    head.prev = id;
                }
                self.links.insert(
                    id,
                    RingLinks {
                        prev: tail_id,
                        next: head_id,
                    },
                );
            }
        }
        self.count = self.count.saturating_add(1);
        self.added = true;
        self.changed = true;
    }

    /// Removes `id` from the ring matching `AddToRemoveFromSceneRing`.
    pub fn remove(&mut self, id: FrameId) -> bool {
        let Some(node) = self.links.remove(&id) else {
            return false;
        };
        if self.head == Some(id) {
            self.head = Some(node.next);
        }
        if node.prev == id {
            self.head = None;
        } else {
            if let Some(prev_node) = self.links.get_mut(&node.prev) {
                prev_node.next = node.next;
            }
            if let Some(next_node) = self.links.get_mut(&node.next) {
                next_node.prev = node.prev;
            }
        }
        self.count = self.count.saturating_sub(1);
        self.changed = true;
        true
    }
}

/// Scene state affected by frame/visual destructors.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SceneCleanupState {
    pub current_camera: Option<FrameId>,
    pub areas: SceneRing,
    pub occluders: SceneRing,
    pub mirrors: Vec<FrameId>,
    pub weather_dummies: Vec<FrameId>,
    pub owned_frames: Vec<FrameId>,
}

/// Sector state affected by light and occluder destructors.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SectorCleanupState {
    pub lights: Vec<FrameId>,
    pub lights_changed: u32,
    pub occluder: Option<FrameId>,
}

/// Singlemesh joint table state affected by `I3D_joint::~I3D_joint`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SinglemeshCleanupState {
    pub joints: Vec<Option<FrameId>>,
}

/// Frame hierarchy node tracked inside `SceneCleanupContext`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FrameLinkRecord {
    pub frame_type: I3dFrameType,
    pub parent: Option<FrameId>,
    pub owner: Option<(FrameId, I3dFrameType)>,
    pub children: Vec<FrameId>,
    pub ref_count: i32,
    pub frm_flags: u32,
    pub shadow_target: Option<FrameId>,
}

impl Default for FrameLinkRecord {
    fn default() -> Self {
        Self {
            frame_type: I3dFrameType::Null,
            parent: None,
            owner: None,
            children: Vec::new(),
            ref_count: 1,
            frm_flags: FRMFLAGS_ON,
            shadow_target: None,
        }
    }
}

/// Free lightmap rectangle (`RECT_STRUCT` in `lightmap.h:39-44`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct FreeLightmapRect {
    pub left: i32,
    pub top: i32,
    pub width: i32,
    pub height: i32,
    pub area: i32,
}

/// Shared lightmap texture block (`TEXBL_STRUCT` in `lightmap.cpp:37-47`).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct LightmapTexBlock {
    pub sx: i16,
    pub sy: i16,
    pub free_area: i32,
    pub lost_area: i32,
    pub free_rects: Vec<FreeLightmapRect>,
    pub offsets: Vec<LightmapOffset>,
    pub texture: Option<TextureId>,
}

impl LightmapTexBlock {
    /// Mirrors `LightMap::m_AddRectToRectList` (`lightmap.cpp:242-285`).
    pub fn add_free_rect(&mut self, left: i32, top: i32, width: i32, height: i32) {
        let min_dim = i32::from(LM_SINGLE_COLOR_SIZE);
        let area = width.saturating_mul(height);
        if width < min_dim || height < min_dim {
            self.lost_area = self.lost_area.saturating_add(area);
            return;
        }
        self.free_area = self.free_area.saturating_add(area);
        let rect = FreeLightmapRect {
            left,
            top,
            width,
            height,
            area,
        };
        let insert_pos = self
            .free_rects
            .iter()
            .position(|existing| existing.area >= area)
            .unwrap_or(self.free_rects.len());
        self.free_rects.insert(insert_pos, rect);
    }
}

/// Recorded lightmap texture fill (`m_pTexture->Fill(&rc, 0xffffffff, 0)`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LightmapFillRecord {
    pub texture: TextureId,
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
    pub color: u32,
}

/// Shared `MorphDef` record (`I3d_morph.h:23-42`).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct MorphDefRecord {
    pub ref_count: i32,
    pub num_lods: i32,
    pub num_regions: i32,
    pub region_buffers_live: usize,
    pub destroyed: bool,
}

/// Cleanup environment modeling engine-wide state touched during destruction.
#[derive(Debug, Clone, Default)]
pub struct SceneCleanupContext {
    pub scenes: BTreeMap<SceneId, SceneCleanupState>,
    pub scene_order: Vec<SceneId>,
    pub sectors: BTreeMap<SectorId, SectorCleanupState>,
    pub sound_areas: BTreeMap<SoundId, Vec<FrameId>>,
    pub singlemeshes: BTreeMap<FrameId, SinglemeshCleanupState>,
    pub detached_joint_links: Vec<FrameId>,
    pub models: BTreeMap<FrameId, Vec<FrameId>>,
    pub frame_records: BTreeMap<FrameId, FrameLinkRecord>,
    pub fftree_frames: BTreeSet<FrameId>,
    pub target_members: BTreeSet<FrameId>,
    pub shadow_members: BTreeSet<FrameId>,
    pub tick_list: Vec<FrameId>,
    pub last_destroyed_frame: Option<FrameId>,
    pub driver_landscapes: Vec<FrameId>,
    pub driver_textures: Vec<TextureId>,
    pub recompute_used_vram_calls: u32,
    pub lightmap_pool: Vec<LightmapTexBlock>,
    pub lightmap_fills: Vec<LightmapFillRecord>,
    pub texture_refs: BTreeMap<TextureId, i32>,
    pub material_refs: BTreeMap<MaterialId, i32>,
    pub mesh_refs: BTreeMap<MeshId, i32>,
    pub mesh_level_refs: BTreeMap<MeshLevelId, i32>,
    pub morph_defs: BTreeMap<MorphDefId, MorphDefRecord>,
    pub shared_file_name_refs: BTreeMap<SharedNameId, i32>,
    pub part_element_emitors: BTreeMap<FrameId, Option<FrameId>>,
    pub freed_vb_blocks: Vec<BufferBlockId>,
    pub freed_ib_blocks: Vec<BufferBlockId>,
    pub freed_ipol_sets: Vec<u32>,
    pub freed_scalar_objects: Vec<(&'static str, u32)>,
    pub logs: Vec<String>,
}

impl SceneCleanupContext {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn register_scene(&mut self, scene_id: SceneId) {
        self.scenes.entry(scene_id).or_default();
        if !self.scene_order.contains(&scene_id) {
            self.scene_order.push(scene_id);
        }
    }

    pub fn release_texture(&mut self, tex: TextureId) -> i32 {
        let entry = self.texture_refs.entry(tex).or_insert(1);
        *entry = entry.saturating_sub(1);
        *entry
    }

    pub fn release_material(&mut self, mat: MaterialId) -> i32 {
        let entry = self.material_refs.entry(mat).or_insert(1);
        *entry = entry.saturating_sub(1);
        *entry
    }

    pub fn release_mesh(&mut self, mesh: MeshId) -> i32 {
        let entry = self.mesh_refs.entry(mesh).or_insert(1);
        *entry = entry.saturating_sub(1);
        *entry
    }

    pub fn release_mesh_level(&mut self, level: MeshLevelId) -> i32 {
        let entry = self.mesh_level_refs.entry(level).or_insert(1);
        *entry = entry.saturating_sub(1);
        *entry
    }

    pub fn release_frame(&mut self, frame: FrameId) -> i32 {
        let rec = self.frame_records.entry(frame).or_default();
        rec.ref_count = rec.ref_count.saturating_sub(1);
        rec.ref_count
    }

    pub fn release_morph_def(&mut self, def_id: MorphDefId) -> i32 {
        let rec = self.morph_defs.entry(def_id).or_insert(MorphDefRecord {
            ref_count: 1,
            num_lods: 0,
            num_regions: 0,
            region_buffers_live: 0,
            destroyed: false,
        });
        rec.ref_count = rec.ref_count.saturating_sub(1);
        if rec.ref_count < 0 {
            self.logs.push(format!(
                "!! RefCount:{} (MorphDef {})",
                rec.ref_count, def_id
            ));
            return 0;
        }
        if rec.ref_count == 0 {
            rec.region_buffers_live = 0;
            rec.destroyed = true;
            return 0;
        }
        rec.ref_count
    }

    pub fn free_vb(&mut self, vb: &mut CompleteVbStruct) {
        if let Some(id) = vb.vb_id.take() {
            self.freed_vb_blocks.push(id);
        }
        vb.buffer_id = None;
        vb.base = 0;
    }

    pub fn free_ib(&mut self, ib: &mut CompleteIbStruct) {
        if let Some(id) = ib.ib_id.take() {
            self.freed_ib_blocks.push(id);
        }
        ib.buffer_id = None;
        ib.base = 0;
    }

    pub fn discard_hr_bound_vol(&mut self, start_frame: FrameId) {
        let mut cur = Some(start_frame);
        let mut guard = 0usize;
        while let Some(fid) = cur {
            if guard > 4096 {
                break;
            }
            guard += 1;
            if let Some(rec) = self.frame_records.get_mut(&fid) {
                rec.frm_flags &= !(FRMFLAGS_HR_BOUND_VALID | FRMFLAGS_HR_BOUND_W_VALID);
                cur = rec.parent;
            } else {
                break;
            }
        }
    }

    fn record_scalar_free(
        &mut self,
        kind: &'static str,
        id: u32,
        flags: u32,
    ) -> ScalarDeleteResult {
        let freed = (flags & SCALAR_DELETE_FREE) != 0;
        if freed {
            self.freed_scalar_objects.push((kind, id));
        }
        ScalarDeleteResult {
            freed,
            kind,
            object_id: id,
        }
    }
}

// ---------------------------------------------------------------------------
// Base `I3D_frame`, `I3D_visual`, `lod`, and `I3D_object`
// ---------------------------------------------------------------------------

/// Base scene graph node (`I3D_frame`, `I3d_frame.h`, `I3d_frame.cpp:67-94`).
#[derive(Debug, Clone, PartialEq)]
pub struct I3dFrame {
    pub id: FrameId,
    pub frame_type: I3dFrameType,
    pub ref_count: i32,
    pub frm_flags: u32,
    pub parent: Option<FrameId>,
    pub owner: Option<(FrameId, I3dFrameType)>,
    pub children: Vec<FrameId>,
    pub name: Option<String>,
    pub property: Option<String>,
    pub user_data: u32,
}

impl Default for I3dFrame {
    fn default() -> Self {
        Self::new(0, I3dFrameType::Null)
    }
}

impl I3dFrame {
    pub fn new(id: FrameId, frame_type: I3dFrameType) -> Self {
        Self {
            id,
            frame_type,
            ref_count: 1,
            frm_flags: FRMFLAGS_UPDATE
                | FRMFLAGS_WMAT_VALID
                | FRMFLAGS_MAT_VALID
                | FRMFLAGS_QUAT_VALID
                | FRMFLAGS_ROT_VALID
                | FRMFLAGS_ON,
            parent: None,
            owner: None,
            children: Vec::new(),
            name: None,
            property: None,
            user_data: 0,
        }
    }

    pub fn name_str(&self) -> &str {
        self.name.as_deref().unwrap_or("")
    }

    /// Runs `I3D_frame::~I3D_frame()` (`I3d_frame.cpp:67-94`).
    pub fn run_destructor(&mut self, ctx: &mut SceneCleanupContext) {
        if (self.frm_flags & FRMFLAGS_FFTREE) != 0 {
            ctx.fftree_frames.remove(&self.id);
            self.frm_flags &= !FRMFLAGS_FFTREE;
        }
        if let Some((owner_id, owner_type)) = self.owner.take() {
            match owner_type {
                I3dFrameType::Model => {
                    if let Some(frames) = ctx.models.get_mut(&owner_id) {
                        frames.retain(|&fid| fid != self.id);
                    }
                }
                I3dFrameType::Scene => {
                    if let Some(scene) = ctx.scenes.get_mut(&owner_id) {
                        scene.owned_frames.retain(|&fid| fid != self.id);
                    }
                }
                other => {
                    ctx.logs.push(format!(
                        "!! Invalid owner type:{} owner:{} frame:{} {} I3D_frame::DeleteFromOwner()",
                        other as i32,
                        owner_id,
                        self.id,
                        self.name_str()
                    ));
                }
            }
        }
        if (self.frm_flags & FRMFLAGS_TARGET) != 0 {
            ctx.target_members.remove(&self.id);
            self.frm_flags &= !FRMFLAGS_TARGET;
        }
        if (self.frm_flags & FRMFLAGS_SHADOW) != 0 {
            ctx.shadow_members.remove(&self.id);
            self.frm_flags &= !FRMFLAGS_SHADOW;
        }
        if (self.frm_flags & FRMFLAGS_TICK) != 0 {
            ctx.tick_list.retain(|&fid| fid != self.id);
            self.frm_flags &= !FRMFLAGS_TICK;
        }
        if let Some(parent_id) = self.parent.take() {
            if let Some(parent_rec) = ctx.frame_records.get_mut(&parent_id) {
                parent_rec.children.retain(|&cid| cid != self.id);
            }
        }
        let child_ids = std::mem::take(&mut self.children);
        for child_id in child_ids {
            if let Some(child_rec) = ctx.frame_records.get_mut(&child_id) {
                if child_rec.parent != Some(self.id) {
                    ctx.logs.push(format!(
                        "!! Bad child in list I3D_frame destructor this:{} {} child:{}",
                        self.id,
                        self.name_str(),
                        child_id
                    ));
                    break;
                }
                if child_rec.frame_type == I3dFrameType::Shadow {
                    child_rec.shadow_target = None;
                }
                child_rec.parent = None;
            }
        }
        self.property = None;
        self.name = None;
        if let Some(rec) = ctx.frame_records.get_mut(&self.id) {
            rec.parent = None;
            rec.owner = None;
            rec.children.clear();
        }
        ctx.last_destroyed_frame = Some(self.id);
    }

    /// `0x1a980` (`0x1001a980`) `I3D_frame::scalar deleting destructor` (`I3d_frame.h`).
    pub fn scalar_deleting_destructor(
        &mut self,
        flags: u32,
        ctx: &mut SceneCleanupContext,
    ) -> ScalarDeleteResult {
        self.run_destructor(ctx);
        ctx.record_scalar_free("I3D_frame", self.id, flags)
    }
}

/// Visual base (`I3D_visual`, `I3d_visual.h`, `I3d_visual.cpp:8-27`).
#[derive(Debug, Clone, PartialEq)]
pub struct I3dVisual {
    pub frame: I3dFrame,
    pub visual_type: I3dVisualType,
    pub vis_flags: u32,
    pub sort_dist: f32,
}

impl Default for I3dVisual {
    fn default() -> Self {
        Self::new(0, I3dVisualType::Object)
    }
}

impl I3dVisual {
    pub fn new(id: FrameId, visual_type: I3dVisualType) -> Self {
        Self {
            frame: I3dFrame::new(id, I3dFrameType::Visual),
            visual_type,
            vis_flags: VISF_SHADOW | VISF_PROJECTOR,
            sort_dist: 0.0,
        }
    }

    pub fn run_destructor(&mut self, ctx: &mut SceneCleanupContext) {
        // I3D_visual::~I3D_visual() is empty and chains into I3D_frame::~I3D_frame().
        self.frame.run_destructor(ctx);
    }
}

/// Per-LOD lighting vertex buffer state (`lod`, `I3d_object.h:20-43`, `I3d_object.cpp:175-178`).
#[derive(Debug, Clone, PartialEq)]
pub struct ObjectLod {
    pub lights_changed: u32,
    pub update_count: u32,
    pub light_key: u32,
    pub vb: CompleteVbStruct,
    pub u_ofs: f32,
    pub v_ofs: f32,
    pub env_u_ofs: f32,
    pub env_v_ofs: f32,
    pub dirty: bool,
    pub alpha_dirty: bool,
    pub alpha: u8,
}

impl Default for ObjectLod {
    fn default() -> Self {
        Self {
            lights_changed: u32::MAX,
            update_count: u32::MAX,
            light_key: u32::MAX,
            vb: CompleteVbStruct::default(),
            u_ofs: 0.0,
            v_ofs: 0.0,
            env_u_ofs: 0.0,
            env_v_ofs: 0.0,
            dirty: false,
            alpha_dirty: false,
            alpha: 0xff,
        }
    }
}

impl ObjectLod {
    /// Mirrors `lod::~lod()` (`I3d_object.cpp:175-178`).
    pub fn run_destructor(&mut self, ctx: &mut SceneCleanupContext) {
        ctx.free_vb(&mut self.vb);
    }
}

/// Mesh visual (`I3D_object`, `I3d_object.h:55-110`, `I3d_object.cpp:13-35`).
#[derive(Debug, Clone, PartialEq)]
pub struct I3dObject {
    pub visual: I3dVisual,
    pub mesh: Option<MeshId>,
    pub lods: Vec<Option<ObjectLod>>,
    pub cur_lod: u32,
    pub lightness: f32,
    pub transparency: f32,
    pub fade: f32,
}

impl Default for I3dObject {
    fn default() -> Self {
        Self::new(0)
    }
}

impl I3dObject {
    pub fn new(id: FrameId) -> Self {
        let mut visual = I3dVisual::new(id, I3dVisualType::Object);
        visual.vis_flags |= VISF_OBJECT;
        Self {
            visual,
            mesh: None,
            lods: vec![None; I3D_MAX_LODS],
            cur_lod: 0,
            lightness: 1.0,
            transparency: 1.0,
            fade: 1.0,
        }
    }

    /// Mirrors `I3D_object::~I3D_object()` (`I3d_object.cpp:28-35`).
    pub fn run_destructor(&mut self, ctx: &mut SceneCleanupContext) {
        for slot in &mut self.lods {
            if let Some(mut lod) = slot.take() {
                lod.run_destructor(ctx);
            }
        }
        if let Some(mesh_id) = self.mesh.take() {
            ctx.release_mesh(mesh_id);
        }
        self.visual.run_destructor(ctx);
    }

    /// `0x36820` (`0x10036820`) `I3D_object::scalar deleting destructor` (`I3d_object.h:112-114`).
    pub fn scalar_deleting_destructor(
        &mut self,
        flags: u32,
        ctx: &mut SceneCleanupContext,
    ) -> ScalarDeleteResult {
        self.run_destructor(ctx);
        ctx.record_scalar_free("I3D_object", self.visual.frame.id, flags)
    }
}

// ---------------------------------------------------------------------------
// Derived Frames & Visuals -- All Remaining Scalar Deleting Destructors
// ---------------------------------------------------------------------------

/// Audio area (`I3D_area`, `I3d_area.h`, `I3d_area.cpp:19-49`).
#[derive(Debug, Clone, PartialEq)]
pub struct I3dArea {
    pub frame: I3dFrame,
    pub verts: Vec<Vec3>,
    pub verts_w: Vec<Vec3>,
    pub faces: Vec<u16>,
    pub planes: Vec<Plane>,
    pub scene: Option<SceneId>,
    pub last_update_count: i32,
    pub sounds: SoundPtrList,
    pub switch_fade_time: u32,
}

impl Default for I3dArea {
    fn default() -> Self {
        Self::new(0)
    }
}

impl I3dArea {
    pub fn new(id: FrameId) -> Self {
        let mut frame = I3dFrame::new(id, I3dFrameType::Area);
        frame.frm_flags |= FRMFLAGS_HR_AREAS;
        Self {
            frame,
            verts: Vec::new(),
            verts_w: Vec::new(),
            faces: Vec::new(),
            planes: Vec::new(),
            scene: None,
            last_update_count: 0,
            sounds: SoundPtrList::new(),
            switch_fade_time: 500,
        }
    }

    /// Mirrors `I3D_area::DeleteSound` (`I3d_area.cpp:212-220`).
    pub fn delete_sound(&mut self, sound: SoundId, ctx: &mut SceneCleanupContext) -> bool {
        self.last_update_count = -1;
        if !self.sounds.find(sound) {
            return false;
        }
        if let Some(areas) = ctx.sound_areas.get_mut(&sound) {
            areas.retain(|&aid| aid != self.frame.id);
        }
        self.sounds.remove(sound)
    }

    /// Mirrors `I3D_area::AddToRemoveFromSceneRing(NULL)` (`I3d_area.cpp:54-68`).
    pub fn remove_from_scene_ring(&mut self, ctx: &mut SceneCleanupContext) {
        if let Some(scn_id) = self.scene.take() {
            if let Some(scene) = ctx.scenes.get_mut(&scn_id) {
                scene.areas.remove(self.frame.id);
            }
        }
    }

    /// `0x5290` (`0x10005290`) `I3D_area::scalar deleting destructor` (`I3d_area.h:67-69`, `I3d_area.cpp:39-49`).
    pub fn scalar_deleting_destructor(
        &mut self,
        flags: u32,
        ctx: &mut SceneCleanupContext,
    ) -> ScalarDeleteResult {
        while let Some(sound) = self.sounds.get(0) {
            if !self.delete_sound(sound, ctx) {
                break;
            }
        }
        self.sounds.destroy();
        self.verts.clear();
        self.verts_w.clear();
        self.faces.clear();
        self.planes.clear();
        self.remove_from_scene_ring(ctx);
        self.frame.run_destructor(ctx);
        ctx.record_scalar_free("I3D_area", self.frame.id, flags)
    }
}

/// Camera-facing visual (`I3D_billboard`, `I3d_billboard.h:24-57`, `I3d_billboard.cpp:19-33`).
#[derive(Debug, Clone, PartialEq)]
pub struct I3dBillboard {
    pub object: I3dObject,
    pub rot_axis: u32,
    pub axis_mode: i32,
    pub env_dummy: Option<FrameId>,
}

impl Default for I3dBillboard {
    fn default() -> Self {
        Self::new(0)
    }
}

impl I3dBillboard {
    pub fn new(id: FrameId) -> Self {
        let mut object = I3dObject::new(id);
        object.visual.visual_type = I3dVisualType::Billboard;
        Self {
            object,
            rot_axis: BBAXIS_Z,
            axis_mode: BBMODE_FACE,
            env_dummy: None,
        }
    }

    /// `0x5df0` (`0x10005df0`) `I3D_billboard::scalar deleting destructor` (`I3d_billboard.h:55-57`, `I3d_billboard.cpp:31-33`).
    pub fn scalar_deleting_destructor(
        &mut self,
        flags: u32,
        ctx: &mut SceneCleanupContext,
    ) -> ScalarDeleteResult {
        self.env_dummy = None;
        self.object.run_destructor(ctx);
        ctx.record_scalar_free("I3D_billboard", self.object.visual.frame.id, flags)
    }
}

/// Screen-space lens flare (`I3D_lensflare`, `I3d_billboard.h:84-150`, `I3d_billboard.cpp:897-908`).
#[derive(Debug, Clone, PartialEq)]
pub struct I3dLensflare {
    pub object: I3dObject,
    pub intensity: f32,
    pub size: f32,
    pub glows: GlowList,
    pub range: f32,
}

impl Default for I3dLensflare {
    fn default() -> Self {
        Self::new(0)
    }
}

impl I3dLensflare {
    pub fn new(id: FrameId) -> Self {
        let mut object = I3dObject::new(id);
        object.visual.visual_type = I3dVisualType::Lensf;
        Self {
            object,
            intensity: 1.0,
            size: 1.0,
            glows: GlowList::new(),
            range: 300.0,
        }
    }

    /// `0x9610` (`0x10009610`) `I3D_lensflare::scalar deleting destructor` (`I3d_billboard.h:148-150`, `I3d_billboard.cpp:897-908`).
    pub fn scalar_deleting_destructor(
        &mut self,
        flags: u32,
        ctx: &mut SceneCleanupContext,
    ) -> ScalarDeleteResult {
        for glow in self.glows.as_slice() {
            if let Some(mat_id) = glow.mat {
                ctx.release_material(mat_id);
            }
        }
        self.glows.clear();
        self.object.run_destructor(ctx);
        ctx.record_scalar_free("I3D_lensflare", self.object.visual.frame.id, flags)
    }
}

/// Camera frame (`I3D_camera`, `I3d_camera.h:25-89`, `I3d_camera.cpp:42-46`).
#[derive(Debug, Clone, PartialEq)]
pub struct I3dCamera {
    pub frame: I3dFrame,
    pub fov_a: f32,
    pub ncp: f32,
    pub fcp: f32,
    pub scene: Option<SceneId>,
    pub sector: Option<SectorId>,
}

impl Default for I3dCamera {
    fn default() -> Self {
        Self::new(0)
    }
}

impl I3dCamera {
    pub fn new(id: FrameId) -> Self {
        let mut frame = I3dFrame::new(id, I3dFrameType::Camera);
        frame.frm_flags |= FRMFLAGS_NO_CULL;
        Self {
            frame,
            fov_a: std::f32::consts::FRAC_PI_4,
            ncp: 1.0,
            fcp: 1000.0,
            scene: None,
            sector: None,
        }
    }

    /// `0xb250` (`0x1000b250`) `I3D_camera::scalar deleting destructor` (`I3d_camera.h:87-89`, `I3d_camera.cpp:42-46`).
    pub fn scalar_deleting_destructor(
        &mut self,
        flags: u32,
        ctx: &mut SceneCleanupContext,
    ) -> ScalarDeleteResult {
        if let Some(scn_id) = self.scene.take() {
            if let Some(scene) = ctx.scenes.get_mut(&scn_id) {
                scene.current_camera = None;
            }
        }
        self.sector = None;
        self.frame.run_destructor(ctx);
        ctx.record_scalar_free("I3D_camera", self.frame.id, flags)
    }
}

/// Bounding-box dummy frame (`I3D_dummy`, `I3d_dummy.h:19-59`, `I3d_dummy.cpp:19-25`).
#[derive(Debug, Clone, PartialEq)]
pub struct I3dDummy {
    pub frame: I3dFrame,
    pub bbox_min: Vec3,
    pub bbox_max: Vec3,
    pub dummy_flags: u32,
}

impl Default for I3dDummy {
    fn default() -> Self {
        Self::new(0)
    }
}

impl I3dDummy {
    pub fn new(id: FrameId) -> Self {
        Self {
            frame: I3dFrame::new(id, I3dFrameType::Dummy),
            bbox_min: Vec3::new(1e16, 1e16, 1e16),
            bbox_max: Vec3::new(-1e16, -1e16, -1e16),
            dummy_flags: 0,
        }
    }

    /// `0x1a240` (`0x1001a240`) `I3D_dummy::scalar deleting destructor` (`I3d_dummy.h:57-59`, `I3d_dummy.cpp:19-25`).
    pub fn scalar_deleting_destructor(
        &mut self,
        flags: u32,
        ctx: &mut SceneCleanupContext,
    ) -> ScalarDeleteResult {
        if (self.frame.frm_flags & FRMFLAGS_WEATHER) != 0 {
            for &scn_id in ctx.scene_order.iter().rev() {
                if let Some(scene) = ctx.scenes.get_mut(&scn_id) {
                    scene.weather_dummies.retain(|&fid| fid != self.frame.id);
                }
            }
            self.frame.frm_flags &= !FRMFLAGS_WEATHER;
        }
        self.frame.run_destructor(ctx);
        ctx.record_scalar_free("I3D_dummy", self.frame.id, flags)
    }
}

/// Skeletal bone joint (`I3D_joint`, `I3d_joint.h:19-45`, `I3d_joint.cpp:24-33`).
#[derive(Debug, Clone, PartialEq)]
pub struct I3dJoint {
    pub frame: I3dFrame,
    pub index: u32,
    pub joint_flags: u32,
    pub singlemesh: Option<FrameId>,
}

impl Default for I3dJoint {
    fn default() -> Self {
        Self::new(0)
    }
}

impl I3dJoint {
    pub fn new(id: FrameId) -> Self {
        Self {
            frame: I3dFrame::new(id, I3dFrameType::Joint),
            index: 0,
            joint_flags: 0,
            singlemesh: None,
        }
    }

    /// `0x1edc0` (`0x1001edc0`) `I3D_joint::scalar deleting destructor` (`I3d_joint.h:43-45`, `I3d_joint.cpp:24-33`).
    pub fn scalar_deleting_destructor(
        &mut self,
        flags: u32,
        ctx: &mut SceneCleanupContext,
    ) -> ScalarDeleteResult {
        if let Some(sm_id) = self.singlemesh.take() {
            let slot_idx = self.index as usize;
            if let Some(sm) = ctx.singlemeshes.get_mut(&sm_id) {
                if let Some(slot) = sm.joints.get_mut(slot_idx) {
                    if let Some(prev_joint) = slot.take() {
                        ctx.detached_joint_links.push(prev_joint);
                    }
                }
            }
        }
        self.frame.run_destructor(ctx);
        ctx.record_scalar_free("I3D_joint", self.frame.id, flags)
    }
}

/// ROAM landscape patch (`I3D_landpatch`, `I3d_landscape.h:35-88`, `I3d_landscape.cpp:71-73`).
#[derive(Debug, Clone, PartialEq)]
pub struct I3dLandpatch {
    pub visual: I3dVisual,
    pub world_x: i32,
    pub world_y: i32,
    pub variance_dirty: u8,
    pub texture: Option<TextureId>,
}

impl Default for I3dLandpatch {
    fn default() -> Self {
        Self::new(0)
    }
}

impl I3dLandpatch {
    pub fn new(id: FrameId) -> Self {
        Self {
            visual: I3dVisual::new(id, I3dVisualType::Landpatch),
            world_x: 0,
            world_y: 0,
            variance_dirty: 1,
            texture: None,
        }
    }

    pub fn run_destructor(&mut self, ctx: &mut SceneCleanupContext) {
        // I3D_landpatch::~I3D_landpatch() is empty and chains into I3D_visual::~I3D_visual().
        self.visual.run_destructor(ctx);
    }

    /// `0x1efa0` (`0x1001efa0`) `I3D_landpatch::scalar deleting destructor` (`I3d_landscape.h:86-88`, `I3d_landscape.cpp:71-73`).
    pub fn scalar_deleting_destructor(
        &mut self,
        flags: u32,
        ctx: &mut SceneCleanupContext,
    ) -> ScalarDeleteResult {
        self.run_destructor(ctx);
        ctx.record_scalar_free("I3D_landpatch", self.visual.frame.id, flags)
    }
}

/// ROAM landscape (`I3D_landscape`, `I3d_landscape.h:94-130`, `I3d_landscape.cpp:350-355`).
#[derive(Debug, Clone, PartialEq)]
pub struct I3dLandscape {
    pub frame: I3dFrame,
    pub patches: Vec<I3dLandpatch>,
    pub height_map: Option<Vec<u8>>,
}

impl Default for I3dLandscape {
    fn default() -> Self {
        Self::new(0)
    }
}

impl I3dLandscape {
    pub fn new(id: FrameId) -> Self {
        Self {
            frame: I3dFrame::new(id, I3dFrameType::Landscape),
            patches: Vec::new(),
            height_map: None,
        }
    }

    /// `0x1fca0` (`0x1001fca0`) `I3D_landscape::scalar deleting destructor` (`I3d_landscape.h:128-130`, `I3d_landscape.cpp:350-355`).
    pub fn scalar_deleting_destructor(
        &mut self,
        flags: u32,
        ctx: &mut SceneCleanupContext,
    ) -> ScalarDeleteResult {
        ctx.driver_landscapes.retain(|&lid| lid != self.frame.id);
        self.height_map = None;
        // Destroy embedded m_Patches in reverse C++ member-array order.
        for patch in self.patches.iter_mut().rev() {
            patch.run_destructor(ctx);
        }
        self.patches.clear();
        self.frame.run_destructor(ctx);
        ctx.record_scalar_free("I3D_landscape", self.frame.id, flags)
    }
}

/// Scene light (`I3D_light`, `I3d_light.h:42-104`, `I3d_light.cpp:49-54`).
#[derive(Debug, Clone, PartialEq)]
pub struct I3dLight {
    pub frame: I3dFrame,
    pub sectors: Vec<SectorId>,
    pub mode: u32,
    pub power: f32,
    pub diffuse: Vec3,
}

impl Default for I3dLight {
    fn default() -> Self {
        Self::new(0)
    }
}

impl I3dLight {
    pub fn new(id: FrameId) -> Self {
        Self {
            frame: I3dFrame::new(id, I3dFrameType::Light),
            sectors: Vec::new(),
            mode: 0xff6b,
            power: 1.0,
            diffuse: Vec3::new(1.0, 1.0, 1.0),
        }
    }

    /// `0x20740` (`0x10020740`) `I3D_light::scalar deleting destructor` (`I3d_light.h:102-104`, `I3d_light.cpp:49-54`).
    pub fn scalar_deleting_destructor(
        &mut self,
        flags: u32,
        ctx: &mut SceneCleanupContext,
    ) -> ScalarDeleteResult {
        for &sector_id in &self.sectors {
            if let Some(sector) = ctx.sectors.get_mut(&sector_id) {
                let before = sector.lights.len();
                sector.lights.retain(|&lid| lid != self.frame.id);
                if sector.lights.len() != before {
                    sector.lights_changed = sector.lights_changed.wrapping_add(1);
                }
            }
        }
        self.sectors.clear();
        self.frame.run_destructor(ctx);
        ctx.record_scalar_free("I3D_light", self.frame.id, flags)
    }
}

// ---------------------------------------------------------------------------
// `litLod`, `LightMap`, and `I3D_lit_object` (`I3d_lit_object.h/.cpp`, `lightmap.cpp`)
// ---------------------------------------------------------------------------

/// Lit vertex index/rectangle mapping (`VERTEX_INFO`, `I3d_lit_object.h:11-14`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct VertexInfo {
    pub vertex: u16,
    pub rect: u16,
}

/// Packed lightmap offset (`OFFSET_STRUCT`, `lightmap.h:47-50`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct LightmapOffset {
    pub x: i32,
    pub y: i32,
    pub rotated: bool,
}

/// Lightmap rectangle (`RECTANGLE_INFO`, `lightmap.h:14-21`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct RectangleInfo {
    pub sx: i16,
    pub sy: i16,
    pub tex_sx: i16,
    pub tex_sy: i16,
    pub area: i32,
    pub u: f32,
    pub v: f32,
    pub data: Option<Vec<u8>>,
    pub tex_data: Option<Vec<u8>>,
}

/// Packed lightmap atlas reference (`LightMap`, `lightmap.h:56-84`, `lightmap.cpp:185-237`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct LightMap {
    pub texture: Option<TextureId>,
    pub offset_list: Vec<LightmapOffset>,
    pub order_list: Vec<u16>,
    pub area: i32,
}

impl LightMap {
    /// Mirrors `LightMap::~LightMap()` (`lightmap.cpp:185-237`).
    pub fn run_destructor(&mut self, rects: &[RectangleInfo], ctx: &mut SceneCleanupContext) {
        let Some(tex_id) = self.texture.take() else {
            self.offset_list.clear();
            self.order_list.clear();
            return;
        };
        let remaining = ctx.release_texture(tex_id);
        if remaining <= 0 {
            ctx.driver_textures.retain(|&tid| tid != tex_id);
            ctx.recompute_used_vram_calls = ctx.recompute_used_vram_calls.saturating_add(1);
            if let Some(pos) = ctx
                .lightmap_pool
                .iter()
                .position(|tb| tb.texture == Some(tex_id))
            {
                ctx.lightmap_pool[pos].free_rects.clear();
                ctx.lightmap_pool[pos].offsets.clear();
                ctx.lightmap_pool.remove(pos);
            }
        } else if let Some(pos) = ctx
            .lightmap_pool
            .iter()
            .rposition(|tb| tb.texture == Some(tex_id))
        {
            let mut tb = ctx.lightmap_pool.remove(pos);
            let pair_count = self.order_list.len().min(self.offset_list.len());
            for j in 0..pair_count {
                let rect_idx = usize::from(self.order_list[j]);
                let Some(ri) = rects.get(rect_idx) else {
                    continue;
                };
                let off = self.offset_list[j];
                let (w, h) = if off.rotated {
                    (i32::from(ri.tex_sy), i32::from(ri.tex_sx))
                } else {
                    (i32::from(ri.tex_sx), i32::from(ri.tex_sy))
                };
                tb.add_free_rect(off.x, off.y, w, h);
                ctx.lightmap_fills.push(LightmapFillRecord {
                    texture: tex_id,
                    left: off.x,
                    top: off.y,
                    right: off.x.saturating_add(w),
                    bottom: off.y.saturating_add(h),
                    color: 0xffff_ffff,
                });
            }
            let insert_pos = ctx
                .lightmap_pool
                .iter()
                .position(|existing| existing.free_area >= tb.free_area)
                .unwrap_or(ctx.lightmap_pool.len());
            ctx.lightmap_pool.insert(insert_pos, tb);
        }
        self.offset_list.clear();
        self.order_list.clear();
    }
}

/// Lit object LOD (`litLod`, `I3d_lit_object.h:22-107`, `I3d_lit_object.cpp:2096-2126`).
#[derive(Debug, Clone, PartialEq)]
pub struct LitLod {
    pub id: u32,
    pub base: ObjectLod,
    pub num_lvertices: i32,
    pub uv: Option<Vec<TexCoord>>,
    pub lit_uv: Option<Vec<TexCoord>>,
    pub unknown_3c: Option<Vec<u8>>,
    pub vi: Option<Vec<VertexInfo>>,
    pub colors: Option<Vec<u32>>,
    pub pos_vb: CompleteVbStruct,
    pub rectangles: Vec<RectangleInfo>,
    pub lm: Option<LightMap>,
    pub pindex: Vec<Vec<u16>>,
    pub ib: CompleteIbStruct,
    pub mem_size: u32,
}

impl Default for LitLod {
    fn default() -> Self {
        Self::new(0)
    }
}

impl LitLod {
    pub fn new(id: u32) -> Self {
        let base = ObjectLod {
            update_count: 0,
            dirty: true,
            ..ObjectLod::default()
        };
        Self {
            id,
            base,
            num_lvertices: 0,
            uv: None,
            lit_uv: None,
            unknown_3c: None,
            vi: None,
            colors: None,
            pos_vb: CompleteVbStruct::default(),
            rectangles: Vec::new(),
            lm: None,
            pindex: Vec::new(),
            ib: CompleteIbStruct::default(),
            mem_size: 0,
        }
    }

    /// `0x29f60` (`0x10029f60`) `litLod::scalar deleting destructor` (`I3d_lit_object.h:105-107`, `I3d_lit_object.cpp:2096-2126`).
    pub fn scalar_deleting_destructor(
        &mut self,
        flags: u32,
        ctx: &mut SceneCleanupContext,
    ) -> ScalarDeleteResult {
        self.uv = None;
        self.lit_uv = None;
        self.unknown_3c = None;
        if let Some(mut lm) = self.lm.take() {
            lm.run_destructor(&self.rectangles, ctx);
        }
        self.pindex.clear();
        for ri in &mut self.rectangles {
            if ri.tex_sx > LM_SINGLE_COLOR_SIZE {
                ri.data = None;
                ri.tex_data = None;
            }
        }
        self.rectangles.clear();
        ctx.free_ib(&mut self.ib);
        self.vi = None;
        if self.mem_size > 0 {
            ctx.free_vb(&mut self.pos_vb);
        } else {
            self.colors = None;
        }
        self.mem_size = 0;
        self.base.run_destructor(ctx);
        ctx.record_scalar_free("litLod", self.id, flags)
    }
}

/// One of a lit object's 6 lighting levels (`S_lit_level`, `I3d_lit_object.h:117-123`).
#[derive(Debug, Clone, PartialEq)]
pub struct LitLevel {
    pub constructed: bool,
    pub mode: u32,
    pub resolution: f32,
    pub angle: f32,
    pub lods: Vec<Option<LitLod>>,
}

impl Default for LitLevel {
    fn default() -> Self {
        Self {
            constructed: false,
            mode: LITMODE_LIGHTMAP,
            resolution: 5.0,
            angle: 45.0,
            lods: vec![None; I3D_MAX_LODS],
        }
    }
}

/// Lightmapped/vertex-lit visual (`I3D_lit_object`, `I3d_lit_object.h:139-179`, `I3d_lit_object.cpp:40-63`).
#[derive(Debug, Clone, PartialEq)]
pub struct I3dLitObject {
    pub object: I3dObject,
    pub active_level: i32,
    pub levels: Vec<LitLevel>,
}

impl Default for I3dLitObject {
    fn default() -> Self {
        Self::new(0)
    }
}

impl I3dLitObject {
    pub fn new(id: FrameId) -> Self {
        let mut object = I3dObject::new(id);
        object.visual.visual_type = I3dVisualType::LitObject;
        Self {
            object,
            active_level: 0,
            levels: vec![LitLevel::default(); I3D_MAX_LIT_LEVELS],
        }
    }

    /// `0x215e0` (`0x100215e0`) `I3D_lit_object::scalar deleting destructor` (`I3d_lit_object.h:177-179`, `I3d_lit_object.cpp:55-63`).
    pub fn scalar_deleting_destructor(
        &mut self,
        flags: u32,
        ctx: &mut SceneCleanupContext,
    ) -> ScalarDeleteResult {
        for level in &mut self.levels {
            for slot in &mut level.lods {
                if let Some(mut lit_lod) = slot.take() {
                    lit_lod.scalar_deleting_destructor(SCALAR_DELETE_FREE, ctx);
                }
            }
        }
        self.object.run_destructor(ctx);
        ctx.record_scalar_free("I3D_lit_object", self.object.visual.frame.id, flags)
    }
}

// ---------------------------------------------------------------------------
// `I3D_anim_material`, `I3D_mirror`, `I3D_model`, `I3D_morph`, `I3D_occluder`,
// `I3D_part_renderer`, `I3D_emitor`
// ---------------------------------------------------------------------------

/// Animated material (`I3D_anim_material`, `I3d_anim_material.h:14-60`, `I3d_material.cpp:220-254`).
#[derive(Debug, Clone, PartialEq)]
pub struct I3dAnimMaterial {
    pub base: I3dMaterial,
    pub textures: Vec<Option<TextureId>>,
    pub last_time: i32,
    pub elapsed: i32,
    pub frame: i32,
    pub env_textures: Vec<Option<TextureId>>,
    pub env_last_time: i32,
    pub env_elapsed: i32,
    pub env_frame: i32,
    pub loop_frame: i32,
    pub frame_delay: i32,
    pub env_loop_frame: i32,
    pub env_frame_delay: i32,
}

impl Default for I3dAnimMaterial {
    fn default() -> Self {
        Self::new(0)
    }
}

impl I3dAnimMaterial {
    pub fn new(id: MaterialId) -> Self {
        let mut base = I3dMaterial::new(id);
        base.flags |= MATF_ANIMATED;
        Self {
            base,
            textures: vec![None],
            last_time: 0,
            elapsed: 0,
            frame: 0,
            env_textures: vec![None],
            env_last_time: 0,
            env_elapsed: 0,
            env_frame: 0,
            loop_frame: 0,
            frame_delay: 0,
            env_loop_frame: 0,
            env_frame_delay: 0,
        }
    }

    /// `0x2b430` (`0x1002b430`) `I3D_anim_material::scalar deleting destructor` (`I3d_anim_material.h:58-60`, `I3d_material.cpp:239-254`).
    pub fn scalar_deleting_destructor(
        &mut self,
        flags: u32,
        ctx: &mut SceneCleanupContext,
    ) -> ScalarDeleteResult {
        for tex_slot in self.textures.iter().rev() {
            if let Some(tex_id) = *tex_slot {
                ctx.release_texture(tex_id);
            }
        }
        self.textures.clear();
        self.base.texture = None;
        for env_slot in self.env_textures.iter().rev() {
            if let Some(tex_id) = *env_slot {
                ctx.release_texture(tex_id);
            }
        }
        self.env_textures.clear();
        self.base.env_texture = None;
        self.base.run_destructor(ctx);
        ctx.record_scalar_free("I3D_anim_material", self.base.id, flags)
    }
}

/// Reflected visual proxy entry inside `I3D_mirror::copies` (`I3d_mirror.cpp:56-60`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MirrorCopyEntry {
    /// Proxy visual (`*p`).
    pub proxy_visual: FrameId,
    /// Original reflected visual stored in `(*p)->m_UserData`.
    pub original_frame: FrameId,
}

/// Planar mirror visual (`I3D_mirror`, `I3d_mirror.h:21-70`, `I3d_mirror.cpp:50-61`).
#[derive(Debug, Clone, PartialEq)]
pub struct I3dMirror {
    pub visual: I3dVisual,
    pub scene: Option<SceneId>,
    pub copies: Vec<MirrorCopyEntry>,
    pub mirror_flags: u32,
    pub color: Vec3,
    pub range: f32,
    pub verts: Vec<Vec3>,
    pub faces: Vec<TriFace>,
}

impl Default for I3dMirror {
    fn default() -> Self {
        Self::new(0)
    }
}

impl I3dMirror {
    pub fn new(id: FrameId) -> Self {
        Self {
            visual: I3dVisual::new(id, I3dVisualType::Mirror),
            scene: None,
            copies: Vec::new(),
            mirror_flags: 0,
            color: Vec3::default(),
            range: 100.0,
            verts: Vec::new(),
            faces: Vec::new(),
        }
    }

    /// `0x318f0` (`0x100318f0`) `I3D_mirror::scalar deleting destructor` (`I3d_mirror.h:68-70`, `I3d_mirror.cpp:50-61`).
    pub fn scalar_deleting_destructor(
        &mut self,
        flags: u32,
        ctx: &mut SceneCleanupContext,
    ) -> ScalarDeleteResult {
        if let Some(scn_id) = self.scene.take() {
            if let Some(scene) = ctx.scenes.get_mut(&scn_id) {
                scene.mirrors.retain(|&mid| mid != self.visual.frame.id);
            }
        }
        self.verts.clear();
        self.faces.clear();
        for copy in &self.copies {
            ctx.release_frame(copy.original_frame);
            ctx.release_frame(copy.proxy_visual);
        }
        self.copies.clear();
        self.visual.run_destructor(ctx);
        ctx.record_scalar_free("I3D_mirror", self.visual.frame.id, flags)
    }
}

/// Frame hierarchy model (`I3D_model`, `I3d_model.h:11-68`, `I3d_model.cpp:25-49`).
#[derive(Debug, Clone, PartialEq)]
pub struct I3dModel {
    pub frame: I3dFrame,
    pub frames: Vec<FrameId>,
    pub ipol_set: Option<u32>,
    pub file_name: Option<SharedNameId>,
}

impl Default for I3dModel {
    fn default() -> Self {
        Self::new(0)
    }
}

impl I3dModel {
    pub fn new(id: FrameId) -> Self {
        Self {
            frame: I3dFrame::new(id, I3dFrameType::Model),
            frames: Vec::new(),
            ipol_set: None,
            file_name: None,
        }
    }

    /// Mirrors `I3D_model::Close()` (`I3d_model.cpp:32-49`).
    pub fn close(&mut self, ctx: &mut SceneCleanupContext) {
        if let Some(ipol_id) = self.ipol_set.take() {
            ctx.freed_ipol_sets.push(ipol_id);
        }
        for &child_id in &self.frames {
            if let Some(rec) = ctx.frame_records.get_mut(&child_id) {
                rec.owner = None;
            }
            ctx.release_frame(child_id);
        }
        self.frames.clear();
        if let Some(name_id) = self.file_name.take() {
            let entry = ctx.shared_file_name_refs.entry(name_id).or_insert(1);
            *entry = entry.saturating_sub(1);
        }
        self.frame.frm_flags &= !(FRMFLAGS_HR_BOUND_VALID | FRMFLAGS_HR_BOUND_W_VALID);
        ctx.discard_hr_bound_vol(self.frame.id);
    }

    /// `0x33460` (`0x10033460`) `I3D_model::scalar deleting destructor` (`I3d_model.h:66-68`, `I3d_model.cpp:25-49`).
    pub fn scalar_deleting_destructor(
        &mut self,
        flags: u32,
        ctx: &mut SceneCleanupContext,
    ) -> ScalarDeleteResult {
        self.close(ctx);
        self.frame.run_destructor(ctx);
        ctx.record_scalar_free("I3D_model", self.frame.id, flags)
    }
}

/// Unknown morph resource holder (`S_morph_unknown`, `I3d_morph.h:46-51`, `I3d_morph.cpp:681-692`).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct MorphUnknown {
    pub unknown_00: Vec<Option<MeshLevelId>>,
    pub unknown_20: Vec<Option<MeshLevelId>>,
}

impl MorphUnknown {
    pub fn new() -> Self {
        Self {
            unknown_00: vec![None; 8],
            unknown_20: vec![None; 16],
        }
    }

    pub fn run_destructor(&mut self, ctx: &mut SceneCleanupContext) {
        for slot in self.unknown_00.iter_mut().take(8) {
            if let Some(level_id) = slot.take() {
                ctx.release_mesh_level(level_id);
            }
        }
        for slot in self.unknown_20.iter_mut().take(16) {
            if let Some(level_id) = slot.take() {
                ctx.release_mesh_level(level_id);
            }
        }
    }
}

/// Morph weights and shared definition (`morphBase`, `I3d_morph.h:60-93`, `I3d_morph.cpp:28-41`).
#[derive(Debug, Clone, PartialEq)]
pub struct MorphBase {
    pub flags: u32,
    pub num_levels: i32,
    pub num_regions: i32,
    pub weights: Vec<f32>,
    pub norm_weights: Vec<f32>,
    pub morph_def: Option<MorphDefId>,
    pub unknown_18: Option<MorphUnknown>,
}

impl Default for MorphBase {
    fn default() -> Self {
        Self {
            flags: MORPHF_DIRTY | MORPHF_NO_IMAGE,
            num_levels: 0,
            num_regions: 0,
            weights: Vec::new(),
            norm_weights: Vec::new(),
            morph_def: None,
            unknown_18: None,
        }
    }
}

impl MorphBase {
    /// Mirrors `morphBase::Clear()` (`I3d_morph.cpp:28-41`).
    pub fn clear(&mut self, ctx: &mut SceneCleanupContext) {
        self.flags = (self.flags & !MORPHF_LOADED) | MORPHF_DIRTY;
        self.num_levels = 0;
        self.num_regions = 0;
        self.weights.clear();
        self.norm_weights.clear();
        if let Some(mut unk) = self.unknown_18.take() {
            unk.run_destructor(ctx);
        }
        if let Some(def_id) = self.morph_def.take() {
            ctx.release_morph_def(def_id);
        }
    }
}

/// Morphing mesh visual (`I3D_morph`, `I3d_morph.h:101-120`, `I3d_morph.cpp:312-314`).
#[derive(Debug, Clone, PartialEq)]
pub struct I3dMorph {
    pub object: I3dObject,
    pub morph: MorphBase,
}

impl Default for I3dMorph {
    fn default() -> Self {
        Self::new(0)
    }
}

impl I3dMorph {
    pub fn new(id: FrameId) -> Self {
        let mut object = I3dObject::new(id);
        object.visual.visual_type = I3dVisualType::Morph;
        Self {
            object,
            morph: MorphBase::default(),
        }
    }

    /// `0x34e90` (`0x10034e90`) `I3D_morph::scalar deleting destructor` (`I3d_morph.h:118-120`, `I3d_morph.cpp:312-314`).
    pub fn scalar_deleting_destructor(
        &mut self,
        flags: u32,
        ctx: &mut SceneCleanupContext,
    ) -> ScalarDeleteResult {
        // Reverse inheritance destruction order: morphBase::~morphBase -> I3D_object::~I3D_object.
        self.morph.clear(ctx);
        self.object.run_destructor(ctx);
        ctx.record_scalar_free("I3D_morph", self.object.visual.frame.id, flags)
    }
}

/// Convex visibility occluder (`I3D_occluder`, `I3d_occluder.h:21-79`, `I3d_occluder.cpp:82-105`).
#[derive(Debug, Clone, PartialEq)]
pub struct I3dOccluder {
    pub frame: I3dFrame,
    pub face_flags: Vec<u16>,
    pub verts_w: Vec<Vec3>,
    pub verts: Vec<Vec3>,
    pub faces: Vec<u16>,
    pub edge_sides: Vec<u8>,
    pub edge_faces: Vec<u16>,
    pub planes: Vec<Plane>,
    pub scene: Option<SceneId>,
    pub sector: Option<SectorId>,
    pub radius: f32,
}

impl Default for I3dOccluder {
    fn default() -> Self {
        Self::new(0)
    }
}

impl I3dOccluder {
    pub fn new(id: FrameId) -> Self {
        let mut frame = I3dFrame::new(id, I3dFrameType::Occluder);
        frame.frm_flags |= FRMFLAGS_HR_OCCLUDERS | FRMFLAGS_NO_CULL;
        Self {
            frame,
            face_flags: Vec::new(),
            verts_w: Vec::new(),
            verts: Vec::new(),
            faces: Vec::new(),
            edge_sides: Vec::new(),
            edge_faces: Vec::new(),
            planes: Vec::new(),
            scene: None,
            sector: None,
            radius: 0.0,
        }
    }

    /// Mirrors `I3D_occluder::AddToRemoveFromSceneRing(NULL)` (`I3d_occluder.cpp:110-124`).
    pub fn remove_from_scene_ring(&mut self, ctx: &mut SceneCleanupContext) {
        if let Some(scn_id) = self.scene.take() {
            if let Some(scene) = ctx.scenes.get_mut(&scn_id) {
                scene.occluders.remove(self.frame.id);
            }
        }
    }

    /// `0x3a500` (`0x1003a500`) `I3D_occluder::scalar deleting destructor` (`I3d_occluder.h:77-79`, `I3d_occluder.cpp:82-105`).
    pub fn scalar_deleting_destructor(
        &mut self,
        flags: u32,
        ctx: &mut SceneCleanupContext,
    ) -> ScalarDeleteResult {
        self.face_flags.clear();
        self.verts_w.clear();
        self.verts.clear();
        self.faces.clear();
        self.edge_sides.clear();
        self.edge_faces.clear();
        self.planes.clear();
        if let Some(sector_id) = self.sector.take() {
            if let Some(sector) = ctx.sectors.get_mut(&sector_id) {
                sector.occluder = None;
            }
        }
        self.remove_from_scene_ring(ctx);
        if self.radius == 0.0 {
            ctx.logs.push(format!(
                "!! Destructed occluder was not Builded!!! (this:{}  {})",
                self.frame.id,
                self.frame.name_str()
            ));
        }
        self.frame.run_destructor(ctx);
        ctx.record_scalar_free("I3D_occluder", self.frame.id, flags)
    }
}

/// Particle batch renderer visual (`I3D_part_renderer`, `I3d_internal.h:39-41`, `I3d_particle.cpp:42-94`).
#[derive(Debug, Clone, PartialEq)]
pub struct I3dPartRenderer {
    pub visual: I3dVisual,
    pub mesh_vb: CompleteVbStruct,
    pub mesh_ib: CompleteIbStruct,
    pub quad_vb: CompleteVbStruct,
    pub quad_ib: CompleteIbStruct,
}

impl Default for I3dPartRenderer {
    fn default() -> Self {
        Self::new(0)
    }
}

impl I3dPartRenderer {
    pub fn new(id: FrameId) -> Self {
        Self {
            visual: I3dVisual::new(id, I3dVisualType::Object),
            mesh_vb: CompleteVbStruct::default(),
            mesh_ib: CompleteIbStruct::default(),
            quad_vb: CompleteVbStruct::default(),
            quad_ib: CompleteIbStruct::default(),
        }
    }

    /// `0x3cc80` (`0x1003cc80`) `I3D_part_renderer::scalar deleting destructor` (`I3d_internal.h:39-41`, `I3d_particle.cpp:88-94`).
    pub fn scalar_deleting_destructor(
        &mut self,
        flags: u32,
        ctx: &mut SceneCleanupContext,
    ) -> ScalarDeleteResult {
        ctx.free_vb(&mut self.mesh_vb);
        ctx.free_ib(&mut self.mesh_ib);
        ctx.free_vb(&mut self.quad_vb);
        ctx.free_ib(&mut self.quad_ib);
        self.visual.run_destructor(ctx);
        ctx.record_scalar_free("I3D_part_renderer", self.visual.frame.id, flags)
    }
}

/// Particle emitter frame (`I3D_emitor`, `I3d_emitor.h:54-120`, `I3d_particle.cpp:345-352`).
#[derive(Debug, Clone, PartialEq)]
pub struct I3dEmitor {
    pub frame: I3dFrame,
    pub emitor_id: u16,
    pub mesh: Option<MeshId>,
    pub elements: Vec<FrameId>,
    pub sector: Option<SectorId>,
}

impl Default for I3dEmitor {
    fn default() -> Self {
        Self::new(0, 0)
    }
}

impl I3dEmitor {
    pub fn new(id: FrameId, emitor_id: u16) -> Self {
        Self {
            frame: I3dFrame::new(id, I3dFrameType::Emitor),
            emitor_id,
            mesh: None,
            elements: Vec::new(),
            sector: None,
        }
    }

    /// `0x3df00` (`0x1003df00`) `I3D_emitor::scalar deleting destructor` (`I3d_emitor.h:118-120`, `I3d_particle.cpp:345-352`).
    pub fn scalar_deleting_destructor(
        &mut self,
        flags: u32,
        ctx: &mut SceneCleanupContext,
    ) -> ScalarDeleteResult {
        for &elem_id in &self.elements {
            ctx.part_element_emitors.insert(elem_id, None);
        }
        if let Some(mesh_id) = self.mesh.take() {
            ctx.release_mesh(mesh_id);
        }
        self.elements.clear();
        self.frame.run_destructor(ctx);
        ctx.record_scalar_free("I3D_emitor", self.frame.id, flags)
    }
}

// ---------------------------------------------------------------------------
// Unit Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sound_ptr_list_remove_covers_all_branches_and_destroy() {
        let mut list = SoundPtrList::new();
        assert!(!list.remove(10));

        // Single element branch: mismatch then match.
        assert!(list.push_back(42));
        assert_eq!(list.reserved(), CLIST_GROW_PTR);
        assert!(!list.remove(99));
        assert_eq!(list.size(), 1);
        assert!(list.remove(42));
        assert_eq!(list.size(), 0);
        assert_eq!(list.reserved(), CLIST_GROW_PTR);

        // Multi-element swap-remove (middle), last-element remove, and miss.
        for id in [10, 20, 30, 40] {
            assert!(list.push_back(id));
        }
        assert!(list.remove(20));
        assert_eq!(list.as_slice(), &[10, 40, 30]);
        assert!(list.remove(30));
        assert_eq!(list.as_slice(), &[10, 40]);
        assert!(!list.remove(77));
        assert_eq!(list.as_slice(), &[10, 40]);

        // Destructor frees backing buffer.
        assert!(list.destroy());
        assert_eq!(list.size(), 0);
        assert_eq!(list.reserved(), 0);
        assert!(!list.destroy());
    }

    #[test]
    fn glow_list_reserve_clamps_grows_and_caps() {
        let mut glows = GlowList::new();
        assert!(glows.push_back(GlowStruct {
            pos: 0.25,
            mat: Some(7),
        }));
        assert!(glows.push_back(GlowStruct {
            pos: 0.75,
            mat: Some(8),
        }));
        assert_eq!(glows.reserved(), CLIST_GROW_GLOW);

        // Smaller or negative request is a no-op because res_size >= clamped n.
        assert!(glows.reserve(-5));
        assert!(glows.reserve(1));
        assert_eq!(glows.reserved(), CLIST_GROW_GLOW);
        assert_eq!(glows.size(), 2);

        // Larger request grows capacity while preserving elements.
        assert!(glows.reserve(64));
        assert_eq!(glows.reserved(), 64);
        assert_eq!(glows.size(), 2);
        assert_eq!(glows.as_slice()[0].pos, 0.25);
        assert_eq!(glows.as_slice()[1].mat, Some(8));

        // Excessive capacity is rejected without panicking or losing data.
        assert!(!glows.reserve(i32::MAX));
        assert_eq!(glows.reserved(), 64);
        assert_eq!(glows.size(), 2);
    }

    #[test]
    fn vertex_list_push_back_and_indexing() {
        let mut verts = VertexList::new();
        assert_eq!(verts.at(0), None);
        assert_eq!(verts.at(-1), None);

        for i in 0u16..5 {
            assert!(verts.push_back(VertexStruct {
                pos: Vec3::new(f32::from(i), 1.0, 2.0),
                uv: Vec2::new(0.5, 0.25),
                lit_uv: Vec2::new(0.0, 0.0),
                done: i % 2 == 0,
                index: i,
                normal: Vec3::new(0.0, 1.0, 0.0),
            }));
        }
        // Grow size is 2: capacities step 2 -> 4 -> 6.
        assert_eq!(verts.size(), 5);
        assert_eq!(verts.reserved(), 6);
        assert_eq!(verts.at(3).map(|v| v.index), Some(3));
        assert_eq!(verts.at(5), None);
        assert_eq!(verts.at(-2), None);

        let v2 = verts.at_mut(2).expect("valid vertex index");
        v2.done = false;
        assert_eq!(verts.at(2).map(|v| v.done), Some(false));
    }

    #[test]
    fn material_and_face_group_accessors() {
        let mut mat = I3dMaterial::new(5);
        assert_eq!(mat.get_alpha(), 1.0);
        mat.alpha = 0.35;
        assert_eq!(mat.get_alpha(), 0.35);

        let fg_tail = I3dFaceGroup::new(2, None, 12, None);
        let fg_head = I3dFaceGroup::new(1, Some(mat.id), 48, Some(fg_tail.id));
        assert_eq!(fg_head.get_material(), Some(5));
        assert_eq!(fg_head.num_faces(), 48);
        assert_eq!(fg_head.get_next(), Some(2));
        assert_eq!(fg_tail.get_material(), None);
        assert_eq!(fg_tail.num_faces(), 12);
        assert_eq!(fg_tail.get_next(), None);
    }

    #[test]
    fn xsb_tree_add_r_bst_and_duplicate_ring_and_destroy() {
        let mut tree = TriSideTree::new(16);
        assert!(tree.ok);
        assert_eq!(tree.capacity(), 16);

        let e_mid = TriSide2::from_edge(2, 5, 0, 0);
        let e_low = TriSide2::from_edge(0, 1, 1, 1);
        let e_high = TriSide2::from_edge(4, 9, 2, 2);
        let e_dup1 = TriSide2::from_edge(5, 2, 3, 1); // same undirected key as e_mid
        let e_dup2 = TriSide2::from_edge(2, 5, 4, 2); // third edge on same key

        assert_eq!(tree.add(e_mid), None);
        assert_eq!(tree.add(e_low), None);
        assert_eq!(tree.add(e_high), None);
        assert_eq!(tree.node(0).and_then(|n| n.left), Some(1));
        assert_eq!(tree.node(0).and_then(|n| n.right), Some(2));

        // Duplicate edges chain into node 0's circular next ring and return Some(0).
        assert_eq!(tree.add(e_dup1), Some(0));
        assert_eq!(tree.add(e_dup2), Some(0));
        assert_eq!(tree.num_nodes(), 5);
        assert_eq!(tree.node(0).map(|n| n.next), Some(3));
        assert_eq!(tree.node(3).map(|n| n.next), Some(4));
        assert_eq!(tree.node(4).map(|n| n.next), Some(0));
        assert_eq!(tree.node(3).and_then(|n| n.left), Some(0));
        assert_eq!(tree.node(4).and_then(|n| n.left), Some(0));

        // Direct add_r into non-root subtree.
        tree.tmp = TriSide2::from_edge(1, 0, 5, 0); // matches e_low at node 1
        assert_eq!(tree.add_r(1), Some(1));
        assert_eq!(tree.node(1).map(|n| n.next), Some(5));
        assert_eq!(tree.node(5).map(|n| n.next), Some(1));

        // Out-of-range start_node safely returns None.
        assert_eq!(tree.add_r(99), None);

        assert!(tree.destroy());
        assert!(!tree.ok);
        assert_eq!(tree.num_nodes(), 0);
        assert_eq!(tree.capacity(), 0);
        assert!(!tree.destroy());
    }

    #[test]
    fn frame_scalar_deleting_destructor_unlinks_everything() {
        let mut ctx = SceneCleanupContext::new();
        ctx.register_scene(1);
        ctx.scenes.get_mut(&1).expect("scene").owned_frames.push(10);
        ctx.fftree_frames.insert(10);
        ctx.target_members.insert(10);
        ctx.shadow_members.insert(10);
        ctx.tick_list.push(10);
        ctx.frame_records.insert(
            5,
            FrameLinkRecord {
                children: vec![10],
                ..FrameLinkRecord::default()
            },
        );
        ctx.frame_records.insert(
            11,
            FrameLinkRecord {
                frame_type: I3dFrameType::Shadow,
                parent: Some(10),
                shadow_target: Some(99),
                ..FrameLinkRecord::default()
            },
        );
        ctx.frame_records.insert(
            12,
            FrameLinkRecord {
                parent: Some(999), // mismatched parent triggers log + break
                ..FrameLinkRecord::default()
            },
        );

        let mut frame = I3dFrame::new(10, I3dFrameType::User);
        frame.name = Some("test_frame".to_string());
        frame.property = Some("prop=1".to_string());
        frame.parent = Some(5);
        frame.owner = Some((1, I3dFrameType::Scene));
        frame.children = vec![11, 12];
        frame.frm_flags |= FRMFLAGS_FFTREE | FRMFLAGS_TARGET | FRMFLAGS_SHADOW | FRMFLAGS_TICK;

        let res = frame.scalar_deleting_destructor(SCALAR_DELETE_FREE, &mut ctx);
        assert!(res.freed);
        assert_eq!(res.kind, "I3D_frame");
        assert!(!ctx.fftree_frames.contains(&10));
        assert!(!ctx.target_members.contains(&10));
        assert!(!ctx.shadow_members.contains(&10));
        assert!(ctx.tick_list.is_empty());
        assert!(ctx.scenes[&1].owned_frames.is_empty());
        assert!(ctx.frame_records[&5].children.is_empty());
        assert_eq!(ctx.frame_records[&11].parent, None);
        assert_eq!(ctx.frame_records[&11].shadow_target, None);
        assert_eq!(ctx.last_destroyed_frame, Some(10));
        assert_eq!(ctx.logs.len(), 1);
    }

    #[test]
    fn area_camera_dummy_joint_light_occluder_destructors() {
        let mut ctx = SceneCleanupContext::new();
        ctx.register_scene(1);

        // I3D_area
        ctx.scenes.get_mut(&1).expect("scene").areas.insert(100);
        ctx.scenes.get_mut(&1).expect("scene").areas.insert(101);
        ctx.sound_areas.insert(50, vec![100, 101]);
        let mut area = I3dArea::new(100);
        area.scene = Some(1);
        area.sounds.push_back(50);
        area.verts.push(Vec3::new(1.0, 2.0, 3.0));
        let r = area.scalar_deleting_destructor(SCALAR_DELETE_FREE, &mut ctx);
        assert!(r.freed);
        assert!(area.sounds.is_empty());
        assert_eq!(ctx.sound_areas[&50], vec![101]);
        assert_eq!(ctx.scenes[&1].areas.count, 1);
        assert_eq!(ctx.scenes[&1].areas.head, Some(101));

        // I3D_camera
        ctx.scenes.get_mut(&1).expect("scene").current_camera = Some(102);
        let mut cam = I3dCamera::new(102);
        cam.scene = Some(1);
        let r = cam.scalar_deleting_destructor(0, &mut ctx);
        assert!(!r.freed);
        assert_eq!(ctx.scenes[&1].current_camera, None);

        // I3D_dummy
        ctx.scenes
            .get_mut(&1)
            .expect("scene")
            .weather_dummies
            .push(103);
        let mut dummy = I3dDummy::new(103);
        dummy.frame.frm_flags |= FRMFLAGS_WEATHER;
        let r = dummy.scalar_deleting_destructor(SCALAR_DELETE_FREE, &mut ctx);
        assert!(r.freed);
        assert!(ctx.scenes[&1].weather_dummies.is_empty());

        // I3D_joint
        ctx.singlemeshes.insert(
            200,
            SinglemeshCleanupState {
                joints: vec![None, Some(104)],
            },
        );
        let mut joint = I3dJoint::new(104);
        joint.singlemesh = Some(200);
        joint.index = 1;
        let r = joint.scalar_deleting_destructor(SCALAR_DELETE_FREE, &mut ctx);
        assert!(r.freed);
        assert_eq!(ctx.singlemeshes[&200].joints[1], None);
        assert_eq!(ctx.detached_joint_links, vec![104]);

        // I3D_light
        ctx.sectors.insert(
            300,
            SectorCleanupState {
                lights: vec![105, 106],
                lights_changed: 4,
                occluder: Some(107),
            },
        );
        let mut light = I3dLight::new(105);
        light.sectors.push(300);
        let r = light.scalar_deleting_destructor(SCALAR_DELETE_FREE, &mut ctx);
        assert!(r.freed);
        assert_eq!(ctx.sectors[&300].lights, vec![106]);
        assert_eq!(ctx.sectors[&300].lights_changed, 5);

        // I3D_occluder (unbuilt radius == 0 logs warning)
        ctx.scenes.get_mut(&1).expect("scene").occluders.insert(107);
        let mut occl = I3dOccluder::new(107);
        occl.scene = Some(1);
        occl.sector = Some(300);
        occl.radius = 0.0;
        let r = occl.scalar_deleting_destructor(SCALAR_DELETE_FREE, &mut ctx);
        assert!(r.freed);
        assert_eq!(ctx.sectors[&300].occluder, None);
        assert_eq!(ctx.scenes[&1].occluders.count, 0);
        assert!(ctx.logs.iter().any(|m| m.contains("was not Builded")));
    }

    #[test]
    fn object_billboard_lensflare_landscape_landpatch_destructors() {
        let mut ctx = SceneCleanupContext::new();
        ctx.mesh_refs.insert(10, 2);
        ctx.material_refs.insert(20, 2);
        ctx.material_refs.insert(21, 1);

        // I3D_object
        let mut obj = I3dObject::new(1);
        obj.mesh = Some(10);
        obj.lods[0] = Some(ObjectLod {
            vb: CompleteVbStruct {
                buffer_id: Some(1),
                vb_id: Some(100),
                base: 0,
            },
            ..ObjectLod::default()
        });
        assert!(
            obj.scalar_deleting_destructor(SCALAR_DELETE_FREE, &mut ctx)
                .freed
        );
        assert_eq!(ctx.mesh_refs[&10], 1);
        assert_eq!(ctx.freed_vb_blocks, vec![100]);

        // I3D_billboard
        let mut bb = I3dBillboard::new(2);
        bb.object.mesh = Some(10);
        bb.env_dummy = Some(99);
        assert!(
            bb.scalar_deleting_destructor(SCALAR_DELETE_FREE, &mut ctx)
                .freed
        );
        assert_eq!(bb.env_dummy, None);
        assert_eq!(ctx.mesh_refs[&10], 0);

        // I3D_lensflare
        let mut lf = I3dLensflare::new(3);
        lf.glows.push_back(GlowStruct {
            pos: 0.0,
            mat: Some(20),
        });
        lf.glows.push_back(GlowStruct {
            pos: 0.5,
            mat: Some(21),
        });
        assert!(
            lf.scalar_deleting_destructor(SCALAR_DELETE_FREE, &mut ctx)
                .freed
        );
        assert_eq!(ctx.material_refs[&20], 1);
        assert_eq!(ctx.material_refs[&21], 0);

        // I3D_landpatch standalone
        let mut patch = I3dLandpatch::new(4);
        assert!(
            patch
                .scalar_deleting_destructor(SCALAR_DELETE_FREE, &mut ctx)
                .freed
        );
        assert_eq!(ctx.last_destroyed_frame, Some(4));

        // I3D_landscape with embedded patches
        ctx.driver_landscapes.push(5);
        let mut land = I3dLandscape::new(5);
        land.height_map = Some(vec![0u8; 64]);
        land.patches.push(I3dLandpatch::new(501));
        land.patches.push(I3dLandpatch::new(502));
        assert!(
            land.scalar_deleting_destructor(SCALAR_DELETE_FREE, &mut ctx)
                .freed
        );
        assert!(ctx.driver_landscapes.is_empty());
        assert!(land.height_map.is_none());
        assert!(land.patches.is_empty());
        assert_eq!(ctx.last_destroyed_frame, Some(5));
    }

    #[test]
    fn lit_lod_and_lit_object_destructors_shared_and_last_lightmap() {
        let mut ctx = SceneCleanupContext::new();
        // Texture 70 shared (ref=2), texture 71 last owner (ref=1).
        ctx.texture_refs.insert(70, 2);
        ctx.texture_refs.insert(71, 1);
        ctx.driver_textures.extend([70, 71]);
        ctx.lightmap_pool.push(LightmapTexBlock {
            sx: 256,
            sy: 256,
            free_area: 100,
            lost_area: 0,
            free_rects: Vec::new(),
            offsets: Vec::new(),
            texture: Some(70),
        });
        ctx.lightmap_pool.push(LightmapTexBlock {
            sx: 128,
            sy: 128,
            free_area: 50,
            lost_area: 0,
            free_rects: Vec::new(),
            offsets: Vec::new(),
            texture: Some(71),
        });

        let mut lod_shared = LitLod::new(1);
        lod_shared.mem_size = 512;
        lod_shared.base.vb.vb_id = Some(201);
        lod_shared.pos_vb.vb_id = Some(202);
        lod_shared.ib.ib_id = Some(301);
        lod_shared.rectangles.push(RectangleInfo {
            sx: 8,
            sy: 4,
            tex_sx: 8,
            tex_sy: 4,
            area: 32,
            u: 0.0,
            v: 0.0,
            data: Some(vec![1, 2, 3]),
            tex_data: Some(vec![4, 5]),
        });
        lod_shared.rectangles.push(RectangleInfo {
            sx: 2,
            sy: 2,
            tex_sx: 2,
            tex_sy: 2,
            area: 4,
            u: 0.0,
            v: 0.0,
            data: None,
            tex_data: None,
        });
        lod_shared.lm = Some(LightMap {
            texture: Some(70),
            offset_list: vec![
                LightmapOffset {
                    x: 10,
                    y: 20,
                    rotated: true,
                },
                LightmapOffset {
                    x: 30,
                    y: 40,
                    rotated: false,
                },
            ],
            order_list: vec![0, 1],
            area: 36,
        });

        let mut lod_last = LitLod::new(2);
        lod_last.mem_size = 0; // frees colors instead of pos_vb
        lod_last.colors = Some(vec![0xffff_ffff; 4]);
        lod_last.base.vb.vb_id = Some(203);
        lod_last.lm = Some(LightMap {
            texture: Some(71),
            offset_list: Vec::new(),
            order_list: Vec::new(),
            area: 0,
        });

        let mut lit_obj = I3dLitObject::new(60);
        lit_obj.levels[0].lods[0] = Some(lod_shared);
        lit_obj.levels[1].lods[0] = Some(lod_last);

        let res = lit_obj.scalar_deleting_destructor(SCALAR_DELETE_FREE, &mut ctx);
        assert!(res.freed);
        assert_eq!(ctx.texture_refs[&70], 1);
        assert_eq!(ctx.texture_refs[&71], 0);
        assert_eq!(ctx.driver_textures, vec![70]);
        assert_eq!(ctx.recompute_used_vram_calls, 1);
        // Pool now contains only texture 70 with returned 4x8 rect (rotated) and 2x2 lost area.
        assert_eq!(ctx.lightmap_pool.len(), 1);
        assert_eq!(ctx.lightmap_pool[0].free_area, 132);
        assert_eq!(ctx.lightmap_pool[0].lost_area, 4);
        assert_eq!(ctx.lightmap_fills.len(), 2);
        assert_eq!(ctx.lightmap_fills[0].right, 14);
        assert_eq!(ctx.lightmap_fills[0].bottom, 28);
        assert_eq!(ctx.freed_vb_blocks, vec![202, 201, 203]);
        assert_eq!(ctx.freed_ib_blocks, vec![301]);
    }

    #[test]
    fn anim_material_mirror_model_morph_part_renderer_emitor_destructors() {
        let mut ctx = SceneCleanupContext::new();
        ctx.register_scene(1);
        ctx.texture_refs.insert(1, 1);
        ctx.texture_refs.insert(2, 1);
        ctx.texture_refs.insert(3, 1);

        // I3D_anim_material
        let mut amat = I3dAnimMaterial::new(10);
        amat.textures = vec![Some(1), Some(2)];
        amat.base.texture = Some(1); // must NOT be double-released by base dtor
        amat.env_textures = vec![Some(3)];
        amat.base.env_texture = Some(3);
        assert!(
            amat.scalar_deleting_destructor(SCALAR_DELETE_FREE, &mut ctx)
                .freed
        );
        assert_eq!(ctx.texture_refs[&1], 0);
        assert_eq!(ctx.texture_refs[&2], 0);
        assert_eq!(ctx.texture_refs[&3], 0);

        // I3D_mirror
        ctx.scenes.get_mut(&1).expect("scene").mirrors.push(20);
        ctx.frame_records.insert(
            21,
            FrameLinkRecord {
                ref_count: 2,
                ..FrameLinkRecord::default()
            },
        );
        ctx.frame_records.insert(
            22,
            FrameLinkRecord {
                ref_count: 1,
                ..FrameLinkRecord::default()
            },
        );
        let mut mirror = I3dMirror::new(20);
        mirror.scene = Some(1);
        mirror.copies.push(MirrorCopyEntry {
            proxy_visual: 22,
            original_frame: 21,
        });
        assert!(
            mirror
                .scalar_deleting_destructor(SCALAR_DELETE_FREE, &mut ctx)
                .freed
        );
        assert!(ctx.scenes[&1].mirrors.is_empty());
        assert_eq!(ctx.frame_records[&21].ref_count, 1);
        assert_eq!(ctx.frame_records[&22].ref_count, 0);

        // I3D_model
        ctx.frame_records.insert(
            31,
            FrameLinkRecord {
                owner: Some((30, I3dFrameType::Model)),
                ref_count: 2,
                ..FrameLinkRecord::default()
            },
        );
        ctx.shared_file_name_refs.insert(5, 1);
        let mut model = I3dModel::new(30);
        model.ipol_set = Some(9);
        model.frames.push(31);
        model.file_name = Some(5);
        assert!(
            model
                .scalar_deleting_destructor(SCALAR_DELETE_FREE, &mut ctx)
                .freed
        );
        assert_eq!(ctx.freed_ipol_sets, vec![9]);
        assert_eq!(ctx.frame_records[&31].owner, None);
        assert_eq!(ctx.frame_records[&31].ref_count, 1);
        assert_eq!(ctx.shared_file_name_refs[&5], 0);

        // I3D_morph
        ctx.mesh_level_refs.insert(80, 1);
        ctx.mesh_level_refs.insert(81, 1);
        ctx.morph_defs.insert(
            90,
            MorphDefRecord {
                ref_count: 1,
                num_lods: 1,
                num_regions: 2,
                region_buffers_live: 2,
                destroyed: false,
            },
        );
        ctx.mesh_refs.insert(91, 1);
        let mut morph = I3dMorph::new(40);
        morph.object.mesh = Some(91);
        morph.morph.flags = MORPHF_LOADED;
        morph.morph.morph_def = Some(90);
        let mut unk = MorphUnknown::new();
        unk.unknown_00[0] = Some(80);
        unk.unknown_20[15] = Some(81);
        morph.morph.unknown_18 = Some(unk);
        assert!(
            morph
                .scalar_deleting_destructor(SCALAR_DELETE_FREE, &mut ctx)
                .freed
        );
        assert_eq!(ctx.mesh_level_refs[&80], 0);
        assert_eq!(ctx.mesh_level_refs[&81], 0);
        assert!(ctx.morph_defs[&90].destroyed);
        assert_eq!(ctx.mesh_refs[&91], 0);
        assert_eq!(morph.morph.flags & MORPHF_LOADED, 0);
        assert_ne!(morph.morph.flags & MORPHF_DIRTY, 0);

        // I3D_part_renderer
        let mut pr = I3dPartRenderer::new(50);
        pr.mesh_vb.vb_id = Some(401);
        pr.mesh_ib.ib_id = Some(501);
        pr.quad_vb.vb_id = Some(402);
        pr.quad_ib.ib_id = Some(502);
        assert!(
            pr.scalar_deleting_destructor(SCALAR_DELETE_FREE, &mut ctx)
                .freed
        );
        assert_eq!(ctx.freed_vb_blocks, vec![401, 402]);
        assert_eq!(ctx.freed_ib_blocks, vec![501, 502]);

        // I3D_emitor
        ctx.mesh_refs.insert(92, 1);
        ctx.part_element_emitors.insert(601, Some(60));
        ctx.part_element_emitors.insert(602, Some(60));
        let mut emitor = I3dEmitor::new(60, 7);
        emitor.mesh = Some(92);
        emitor.elements = vec![601, 602];
        assert!(
            emitor
                .scalar_deleting_destructor(SCALAR_DELETE_FREE, &mut ctx)
                .freed
        );
        assert_eq!(ctx.part_element_emitors[&601], None);
        assert_eq!(ctx.part_element_emitors[&602], None);
        assert_eq!(ctx.mesh_refs[&92], 0);
    }
}
