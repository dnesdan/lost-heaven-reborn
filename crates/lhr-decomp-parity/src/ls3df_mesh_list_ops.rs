#![forbid(unsafe_code)]
//! LS3DF Remaining I3D Mesh/List/Tree Ops Part 2 (LS3DF.dll) - ported from mafia-re.
//!
//! Faithful safe-Rust port of 31 LS3DF.dll functions covering:
//! - `C_list<T>` and `C_sort_list<int>` engine containers and element operations
//!   (`C_VBuffer *`, `WE_STRUCT`, `DUMMY_STRUCT`, `I3D_sound *`, `TEXBL_STRUCT`,
//!   `OFFSET_STRUCT`, `VERTEX_STRUCT`, `C_sort_list<int>::ReAllocate`)
//! - Render list destructors (`ADD_FG_HELP_STRUCT`, `PARTICLE_HLP_STRUCT`)
//! - I3D visual/frame/scene/sector/shadow/singlemesh destructors and scalar deleting
//!   destructors (`I3D_part_element`, `I3D_part_base`, `I3D_projector`, `I3D_scene`,
//!   `I3D_sector`, `I3D_shadow`, `I3D_shadow_visual`, `I3D_singlemesh`)
//! - Engine startup (`BreBre::BreBre`) and ISound lifecycle/EAX initialization
//!   (`ISND_3Dlistener::~ISND_3Dlistener`, `ISND_3Dsound`, `ISND_sound`, `ISND_driver::InitEAX`).

/// Maximum number of elements allowed in a single `C_list<T>` allocation.
pub const MAX_LIST_CAPACITY: usize = 1 << 20;

/// Maximum number of entries allowed in a single `C_sort_list<int>` allocation.
pub const MAX_SORT_LIST_CAPACITY: u32 = 1 << 20;

/// Maximum number of mesh LOD levels (`I3D_MAX_LODS`, `I3d_mesh.h`).
pub const I3D_MAX_LODS: usize = 10;

/// Engine version reported by `LS3DF.dll` patch 1.2 (`ENGINE_VERSION`, `ls3df.h`).
pub const ENGINE_VERSION: i32 = 395;

/// Build date string logged by `BreBre::BreBre` (`Globals.cpp`).
pub const ENGINE_BUILD_DATE: &str = "Jun 24 2003";

/// MSVC deleting destructor flag: bit 0 frees the allocated heap block.
pub const DELETE_FLAG_FREE_HEAP: u32 = 0x1;

/// MSVC deleting destructor flag: bit 1 indicates a vector (`delete[]`) teardown.
pub const DELETE_FLAG_VECTOR: u32 = 0x2;

/// Frame flag cleared on shadow-bound frames during `I3D_shadow::Close`.
pub const FRMFLAGS_SHADOW: u32 = 0x8000;

/// Render face-group queue default grow count (`ADD_FG_HELP_STRUCT`, `render_lists.h`).
pub const ADD_FG_DEFAULT_GROW: usize = 0x400;

/// Particle visual queue default grow count (`PARTICLE_HLP_STRUCT`, `render_lists.h`).
pub const PARTICLE_HLP_DEFAULT_GROW: usize = 0x2000;

/// Default `C_list<T>` grow size for 4-byte pointer elements (`128 / 4 = 32`).
pub const PTR_LIST_DEFAULT_GROW: usize = 32;

/// Default `C_list<VERTEX_STRUCT>` / `C_list<S_texture_slot>` grow size (`128 / 44 = 2`).
pub const VERTEX_STRUCT_LIST_DEFAULT_GROW: usize = 2;

/// Default `C_list<TEXBL_STRUCT>` grow size (`128 / 40 = 3`).
pub const TEXBL_LIST_DEFAULT_GROW: usize = 3;

/// Default `C_list<OFFSET_STRUCT>` grow size (`128 / 12 = 10`).
pub const OFFSET_LIST_DEFAULT_GROW: usize = 10;

/// Default `C_list<WE_STRUCT>` grow size (`128 / 72 = 1`).
pub const WE_LIST_DEFAULT_GROW: usize = 1;

/// Default `C_list<DUMMY_STRUCT>` grow size (`128 / 84 = 1`).
pub const DUMMY_LIST_DEFAULT_GROW: usize = 1;

// ---------------------------------------------------------------------------
// DirectSound / EAX 3.0 constants (ISound/ISound.h, ISound/eax.h, IS_driver.cpp)
// ---------------------------------------------------------------------------

/// `ISND_driver::Init` flag: bypass EAX Unified COM object and EAX 3.0 probing.
pub const ISNDINIT_NOEAX: u32 = 0x10;
/// `ISND_driver::Init` flag: disable hardware 3D channel management and EAX probing.
pub const ISNDINIT_NOHWCHANNELS: u32 = 0x20;
/// `ISND_driver` runtime flag: 3D buffer yielded an `IKsPropertySet`.
pub const ISNDINIT_EAX: u32 = 0x100000;
/// `ISND_driver` runtime flag: full EAX 3.0 listener and buffer properties supported.
pub const ISNDINIT_EAX30: u32 = 0x200000;

/// `ISND_sound` flag: software buffer (no hardware 3D channel tracking).
pub const ISND_SYSMEM: u32 = 0x40;

/// DirectSound buffer creation caps used by `ISND_driver::InitEAX`.
pub const DSBCAPS_STATIC: u32 = 0x0000_0002;
pub const DSBCAPS_LOC_HARDWARE: u32 = 0x0000_0004;
pub const DSBCAPS_CTRL_3D: u32 = 0x0000_0010;

/// PCM wave format tag (`WAVE_FORMAT_PCM`).
pub const WAVE_FORMAT_PCM: u16 = 1;

/// `IKsPropertySet::QuerySupport` support flags (`KSPROPERTY_SUPPORT_GET | SET`).
pub const KSPROPERTY_SUPPORT_GET: u32 = 0x1;
pub const KSPROPERTY_SUPPORT_SET: u32 = 0x2;

/// EAX 3.0 property IDs (`ISound/eax.h`).
pub const DSPROPERTY_EAXLISTENER_ALLPARAMETERS: u32 = 1;
pub const DSPROPERTY_EAXLISTENER_ROOM: u32 = 5;
pub const DSPROPERTY_EAXBUFFER_ALLPARAMETERS: u32 = 1;

/// EAX 3.0 minimum room attenuation (-10000 mB = no room effect).
pub const EAXLISTENER_MINROOM: i32 = -10000;

/// 128-bit GUID value matching Win32 `GUID`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Guid {
    pub data1: u32,
    pub data2: u16,
    pub data3: u16,
    pub data4: [u8; 8],
}

/// `DSPROPSETID_EAX30_ListenerProperties` (`ISound/eax.h`).
pub const DSPROPSETID_EAX30_LISTENER_PROPERTIES: Guid = Guid {
    data1: 0xa8fa_6882,
    data2: 0xb476,
    data3: 0x11d3,
    data4: [0xbd, 0xb9, 0x00, 0xc0, 0xf0, 0x2d, 0xdf, 0x87],
};

/// `DSPROPSETID_EAX30_BufferProperties` (`ISound/eax.h`).
pub const DSPROPSETID_EAX30_BUFFER_PROPERTIES: Guid = Guid {
    data1: 0xa8fa_6881,
    data2: 0xb476,
    data3: 0x11d3,
    data4: [0xbd, 0xb9, 0x00, 0xc0, 0xf0, 0x2d, 0xdf, 0x87],
};

// ---------------------------------------------------------------------------
// Basic math / geometry types (`I3d_math.h`)
// ---------------------------------------------------------------------------

/// 2D vector (`S_vector2`).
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

/// 3D vector (`S_vector`).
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

/// 3D plane (`S_plane`: normal + distance).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Plane {
    pub normal: Vec3,
    pub d: f32,
}

/// Four corner vectors of a weather particle (`WE_STRUCT::v[4]`).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Vec3Quad {
    pub corners: [Vec3; 4],
}

/// Three bounding planes of a weather dummy box (`DUMMY_STRUCT::planes[3]`).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct PlaneTriplet {
    pub planes: [Plane; 3],
}

/// Edge lengths of a weather dummy box (`DUMMY_STRUCT::size[3]`).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Vec3Extents {
    pub dims: [f32; 3],
}

/// Result returned by MSVC scalar or vector deleting destructors.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct DeleteReport {
    /// Number of object instances whose destructors ran.
    pub destroyed_count: usize,
    /// Whether the heap-free flag (bit 0) was set.
    pub freed_heap: bool,
    /// Whether vector-delete mode (bit 1) was active.
    pub vector_delete: bool,
}

// ---------------------------------------------------------------------------
// Core `C_list<T>` engine array (`ls3df/ls3df.h`)
// ---------------------------------------------------------------------------

/// Safe Rust equivalent of LS3DF's `C_list<T>` dynamic array.
///
/// Mirrors the exact growth (`grow_size`), reservation (`res_size`), logical
/// element count (`used_size`), swap-removal, and copy-assignment semantics
/// while enforcing an upper capacity bound (`MAX_LIST_CAPACITY`) and atomic
/// staging on reallocation.
#[derive(Debug, Clone)]
pub struct CList<T> {
    storage: Vec<T>,
    res_size: usize,
    used_size: usize,
    grow_size: usize,
}

impl<T: PartialEq> PartialEq for CList<T> {
    fn eq(&self, other: &Self) -> bool {
        let a = self.used_size.min(self.storage.len());
        let b = other.used_size.min(other.storage.len());
        self.storage[..a] == other.storage[..b]
    }
}

impl<T: Eq> Eq for CList<T> {}

impl<T> Default for CList<T> {
    fn default() -> Self {
        Self {
            storage: Vec::new(),
            res_size: 0,
            used_size: 0,
            grow_size: 1,
        }
    }
}

impl<T: Clone + Default> CList<T> {
    /// Creates an empty `CList` with the given growth step (minimum 1).
    pub fn with_grow_size(grow_size: usize) -> Self {
        Self {
            storage: Vec::new(),
            res_size: 0,
            used_size: 0,
            grow_size: grow_size.max(1),
        }
    }

    /// Logical element count (`used_size`).
    pub fn size(&self) -> usize {
        self.used_size
    }

    /// Returns `true` when `used_size == 0`.
    pub fn is_empty(&self) -> bool {
        self.used_size == 0
    }

    /// Reserved element count (`res_size`).
    pub fn reserved(&self) -> usize {
        self.res_size
    }

    /// Configured growth increment (`grow_size`).
    pub fn grow_size(&self) -> usize {
        self.grow_size
    }

    /// Sets the growth step (minimum 1).
    pub fn set_grow_size(&mut self, grow: usize) {
        self.grow_size = grow.max(1);
    }

    /// Empties logical elements while retaining reserved backing storage.
    pub fn reset(&mut self) {
        self.used_size = 0;
    }

    /// Frees backing storage and resets `used_size` and `res_size` to zero.
    pub fn clear(&mut self) {
        self.storage.clear();
        self.storage.shrink_to_fit();
        self.used_size = 0;
        self.res_size = 0;
    }

    /// Returns a slice of the active elements (`0..used_size`).
    pub fn as_slice(&self) -> &[T] {
        let len = self.used_size.min(self.storage.len());
        &self.storage[..len]
    }

    /// Returns a mutable slice of the active elements (`0..used_size`).
    pub fn as_mut_slice(&mut self) -> &mut [T] {
        let len = self.used_size.min(self.storage.len());
        &mut self.storage[..len]
    }

    /// Safe indexed element access.
    pub fn get(&self, index: usize) -> Option<&T> {
        if index < self.used_size {
            self.storage.get(index)
        } else {
            None
        }
    }

    /// Safe mutable indexed element access.
    pub fn get_mut(&mut self, index: usize) -> Option<&mut T> {
        if index < self.used_size {
            self.storage.get_mut(index)
        } else {
            None
        }
    }

    /// Ensures room for at least `n` elements (`C_list<T>::reserve`).
    ///
    /// Returns `false` without mutating state if `n` exceeds `MAX_LIST_CAPACITY`.
    pub fn reserve(&mut self, n: usize) -> bool {
        let target = n.max(self.used_size);
        if self.res_size >= target {
            return true;
        }
        if target > MAX_LIST_CAPACITY {
            return false;
        }
        let mut staged = Vec::new();
        if staged.try_reserve_exact(target).is_err() {
            return false;
        }
        let copy_len = self.used_size.min(self.storage.len());
        for i in 0..copy_len {
            staged.push(self.storage[i].clone());
        }
        staged.resize_with(target, T::default);
        self.storage = staged;
        self.res_size = target;
        true
    }

    /// Appends a copy of `value`, growing by `grow_size` when full.
    ///
    /// Returns `false` if growth would exceed `MAX_LIST_CAPACITY`.
    pub fn push_back(&mut self, value: &T) -> bool {
        if self.used_size >= self.res_size {
            let new_res = match self.res_size.checked_add(self.grow_size.max(1)) {
                Some(v) if v <= MAX_LIST_CAPACITY => v,
                _ => return false,
            };
            if !self.reserve(new_res) {
                return false;
            }
        }
        if self.used_size >= self.storage.len() {
            return false;
        }
        let idx = self.used_size;
        self.used_size += 1;
        self.storage[idx] = value.clone();
        true
    }

    /// Appends a default-constructed element and returns a mutable reference to it.
    pub fn push_back_default(&mut self) -> Option<&mut T> {
        if self.used_size >= self.res_size {
            let new_res = self.res_size.checked_add(self.grow_size.max(1))?;
            if new_res > MAX_LIST_CAPACITY || !self.reserve(new_res) {
                return None;
            }
        }
        if self.used_size >= self.storage.len() {
            return None;
        }
        let idx = self.used_size;
        self.used_size += 1;
        self.storage[idx] = T::default();
        self.storage.get_mut(idx)
    }

    /// Replaces this list with a copy of `other` (`C_list<T>::operator=`).
    ///
    /// Uses atomic staging so failure leaves the destination unchanged.
    pub fn assign_from(&mut self, other: &Self) -> bool {
        let n = other.used_size.min(other.storage.len());
        if n > MAX_LIST_CAPACITY {
            return false;
        }
        let mut staged = Vec::new();
        if staged.try_reserve_exact(n).is_err() {
            return false;
        }
        staged.resize_with(n, T::default);
        // Mirror `while (n--) array[n] = l.array[n];` from ls3df.h.
        for idx in (0..n).rev() {
            staged[idx] = other.storage[idx].clone();
        }
        self.storage = staged;
        self.res_size = n;
        self.used_size = n;
        true
    }

    /// Swap-removes element at `index` (`C_list<T>::erase`).
    pub fn erase(&mut self, index: usize) -> bool {
        if index >= self.used_size || self.used_size > self.storage.len() {
            return false;
        }
        self.used_size -= 1;
        if self.used_size > 0 && index < self.used_size {
            self.storage[index] = self.storage[self.used_size].clone();
        }
        true
    }
}

impl<T: Clone + Default + PartialEq> CList<T> {
    /// Linearly searches active elements for `value` (`C_list<T>::find`).
    pub fn find(&self, value: &T) -> bool {
        let len = self.used_size.min(self.storage.len());
        for i in 0..len {
            if self.storage[i] == *value {
                return true;
            }
        }
        false
    }

    /// Swap-removes the first element equal to `value` (`C_list<T>::remove`).
    pub fn remove(&mut self, value: &T) -> bool {
        let len = self.used_size.min(self.storage.len());
        if len == 0 {
            return false;
        }
        if len == 1 {
            if self.storage[0] != *value {
                return false;
            }
            self.used_size = 0;
            return true;
        }
        for i in 0..(len - 1) {
            if self.storage[i] == *value {
                self.used_size = len - 1;
                self.storage[i] = self.storage[self.used_size].clone();
                return true;
            }
        }
        if self.storage[len - 1] != *value {
            return false;
        }
        self.used_size = len - 1;
        true
    }
}

// ---------------------------------------------------------------------------
// 1. C_list<C_VBuffer *>::push_back (0x41700)
// ---------------------------------------------------------------------------

/// Safe handle list corresponding to `C_list<C_VBuffer *>` (`VBManager.h` / `I3d_particle.cpp`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VBufferPtrList {
    inner: CList<u32>,
}

impl Default for VBufferPtrList {
    fn default() -> Self {
        Self::new()
    }
}

impl VBufferPtrList {
    /// Creates an empty list with default 32-pointer growth (`128 / 4`).
    pub fn new() -> Self {
        Self {
            inner: CList::with_grow_size(PTR_LIST_DEFAULT_GROW),
        }
    }

    /// `C_list<C_VBuffer *>::push_back` (LS3DF.dll `0x10041700`).
    ///
    /// Appends a vertex-buffer handle, growing by `grow_size` when full.
    pub fn push_back(&mut self, vbuffer_id: u32) -> bool {
        self.inner.push_back(&vbuffer_id)
    }

    pub fn size(&self) -> usize {
        self.inner.size()
    }

    pub fn is_empty(&self) -> bool {
        self.inner.is_empty()
    }

    pub fn reserved(&self) -> usize {
        self.inner.reserved()
    }

    pub fn get(&self, index: usize) -> Option<u32> {
        self.inner.get(index).copied()
    }

    pub fn clear(&mut self) {
        self.inner.clear();
    }
}

// ---------------------------------------------------------------------------
// 2. C_sort_list<int>::ReAllocate (0x41770)
// ---------------------------------------------------------------------------

/// Key/value entry sorted by `RadixSort32` (`sort_entry_32`, `RADIX_S.h`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct SortEntry32 {
    pub sort_value: u32,
    pub data: u32,
}

/// Safe Rust equivalent of `C_sort_list<int>` (`render_lists.h`).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SortListI32 {
    base: Vec<SortEntry32>,
    res_num: u32,
    count: u32,
}

impl SortListI32 {
    /// Creates an empty sort list (`base = empty, res_num = 0, count = 0`).
    pub fn new() -> Self {
        Self {
            base: Vec::new(),
            res_num: 0,
            count: 0,
        }
    }

    /// `C_sort_list<int>::ReAllocate` (LS3DF.dll `0x10041770`).
    ///
    /// Allocates a new buffer of `new_res` entries, copies `count` existing
    /// entries, updates `res_num`, and atomically swaps `base`. Rejects requests
    /// that exceed `MAX_SORT_LIST_CAPACITY` or would truncate active entries.
    pub fn reallocate(&mut self, new_res: u32) -> bool {
        if new_res == 0 || new_res > MAX_SORT_LIST_CAPACITY || new_res < self.count {
            return false;
        }
        let target = new_res as usize;
        let copy_len = (self.count as usize).min(self.base.len());
        let mut new_base = Vec::new();
        if new_base.try_reserve_exact(target).is_err() {
            return false;
        }
        new_base.extend_from_slice(&self.base[..copy_len]);
        new_base.resize(target, SortEntry32::default());
        self.base = new_base;
        self.res_num = new_res;
        true
    }

    /// Reserves room for `n` entries, discarding previous contents if growing (`Reserve`).
    pub fn reserve(&mut self, n: u32) -> bool {
        if n <= self.res_num {
            return true;
        }
        if n > MAX_SORT_LIST_CAPACITY {
            return false;
        }
        let target = n as usize;
        let mut new_base = Vec::new();
        if new_base.try_reserve_exact(target).is_err() {
            return false;
        }
        new_base.resize(target, SortEntry32::default());
        self.base = new_base;
        self.res_num = n;
        self.count = 0;
        true
    }

    /// Appends `(data, sort_value)`, doubling capacity when full (`C_sort_list::Add`).
    pub fn add(&mut self, data: i32, sort_value: u32) -> bool {
        if self.count == self.res_num {
            let next_res = if self.res_num == 0 {
                1
            } else {
                match self.res_num.checked_mul(2) {
                    Some(v) => v,
                    None => return false,
                }
            };
            if !self.reallocate(next_res) {
                return false;
            }
        }
        let idx = self.count as usize;
        if idx >= self.base.len() {
            return false;
        }
        self.base[idx] = SortEntry32 {
            sort_value,
            data: data as u32,
        };
        self.count += 1;
        true
    }

    /// Resets logical count without freeing backing storage (`Clear`).
    pub fn clear(&mut self) {
        self.count = 0;
    }

    /// Frees backing storage and resets `res_num` and `count` (`~C_sort_list`).
    pub fn destroy(&mut self) {
        self.base.clear();
        self.base.shrink_to_fit();
        self.res_num = 0;
        self.count = 0;
    }

    /// Sorts the first `num` entries (or all active entries when `num == 0`) ascending
    /// by `sort_value`, matching unsigned `RadixSort32`.
    pub fn sort(&mut self, num: u32) {
        let active = (self.count as usize).min(self.base.len());
        let limit = if num == 0 {
            active
        } else {
            active.min(num as usize)
        };
        self.base[..limit].sort_by_key(|entry| entry.sort_value);
    }

    pub fn count(&self) -> u32 {
        self.count
    }

    pub fn is_empty(&self) -> bool {
        self.count == 0
    }

    pub fn reserved(&self) -> u32 {
        self.res_num
    }

    pub fn get_data(&self, index: usize) -> Option<i32> {
        if index < self.count as usize {
            self.base.get(index).map(|e| e.data as i32)
        } else {
            None
        }
    }

    pub fn get_entry(&self, index: usize) -> Option<SortEntry32> {
        if index < self.count as usize {
            self.base.get(index).copied()
        } else {
            None
        }
    }
}

// ---------------------------------------------------------------------------
// 3 & 4. C_list<WE_STRUCT>::reserve (0x4e6e0) & push_back (0x4e7a0)
// ---------------------------------------------------------------------------

/// Weather particle (`WE_STRUCT`, `I3d_scene.h`, 0x48 bytes).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct WeStruct {
    pub corners: Vec3Quad,
    pub pos: Vec3,
    pub min_y: f32,
    pub angle: f32,
    pub phase: u32,
}

/// Weather particle list (`C_list<WE_STRUCT>`, `I3d_scene.h`).
#[derive(Debug, Clone, PartialEq)]
pub struct WeList {
    inner: CList<WeStruct>,
}

impl Default for WeList {
    fn default() -> Self {
        Self::new()
    }
}

impl WeList {
    /// Creates an empty weather particle list (`grow_size = 128 / 72 = 1`).
    pub fn new() -> Self {
        Self {
            inner: CList::with_grow_size(WE_LIST_DEFAULT_GROW),
        }
    }

    /// `C_list<WE_STRUCT>::reserve` (LS3DF.dll `0x1004e6e0`).
    pub fn reserve(&mut self, n: usize) -> bool {
        self.inner.reserve(n)
    }

    /// `C_list<WE_STRUCT>::push_back` (LS3DF.dll `0x1004e7a0`).
    pub fn push_back(&mut self, element: &WeStruct) -> bool {
        self.inner.push_back(element)
    }

    pub fn size(&self) -> usize {
        self.inner.size()
    }

    pub fn is_empty(&self) -> bool {
        self.inner.is_empty()
    }

    pub fn reserved(&self) -> usize {
        self.inner.reserved()
    }

    pub fn get(&self, index: usize) -> Option<&WeStruct> {
        self.inner.get(index)
    }

    pub fn clear(&mut self) {
        self.inner.clear();
    }
}

// ---------------------------------------------------------------------------
// 5. C_list<DUMMY_STRUCT>::push_back (0x4e880)
// ---------------------------------------------------------------------------

/// Weather exclusion region for a dummy frame (`DUMMY_STRUCT`, `I3d_scene.h`, 0x54 bytes).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct DummyStruct {
    pub dummy_id: u32,
    pub update_count: u32,
    pub planes: PlaneTriplet,
    pub center: Vec3,
    pub radius_2: f32,
    pub size: Vec3Extents,
}

/// Weather dummy list (`C_list<DUMMY_STRUCT>`, `I3d_scene.h`).
#[derive(Debug, Clone, PartialEq)]
pub struct DummyList {
    inner: CList<DummyStruct>,
}

impl Default for DummyList {
    fn default() -> Self {
        Self::new()
    }
}

impl DummyList {
    /// Creates an empty weather dummy list (`grow_size = 128 / 84 = 1`).
    pub fn new() -> Self {
        Self {
            inner: CList::with_grow_size(DUMMY_LIST_DEFAULT_GROW),
        }
    }

    /// `C_list<DUMMY_STRUCT>::push_back` (LS3DF.dll `0x1004e880`).
    pub fn push_back(&mut self, element: &DummyStruct) -> bool {
        self.inner.push_back(element)
    }

    pub fn size(&self) -> usize {
        self.inner.size()
    }

    pub fn is_empty(&self) -> bool {
        self.inner.is_empty()
    }

    pub fn reserved(&self) -> usize {
        self.inner.reserved()
    }

    pub fn get(&self, index: usize) -> Option<&DummyStruct> {
        self.inner.get(index)
    }

    pub fn clear(&mut self) {
        self.inner.clear();
    }
}

// ---------------------------------------------------------------------------
// 6 & 7. VERTEX_STRUCT::VERTEX_STRUCT (0x4e960) &
//        C_list<VERTEX_STRUCT>::C_list (0x7b040)
// ---------------------------------------------------------------------------

/// Lighting vertex record (`VERTEX_STRUCT`, `I3d_lit_object.cpp`, 0x2c bytes).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct VertexStruct {
    pub pos: Vec3,
    pub uv: Vec2,
    pub lit_uv: Vec2,
    pub done: bool,
    pub index: u16,
    pub normal: Vec3,
}

impl VertexStruct {
    /// `VERTEX_STRUCT::VERTEX_STRUCT` (LS3DF.dll `0x1004e960`, folded with `S_plane::S_plane`
    /// for vector constructor iteration).
    ///
    /// Constructs a cleanly zero-initialized lighting vertex.
    pub fn new() -> Self {
        Self {
            pos: Vec3::new(0.0, 0.0, 0.0),
            uv: Vec2::new(0.0, 0.0),
            lit_uv: Vec2::new(0.0, 0.0),
            done: false,
            index: 0,
            normal: Vec3::new(0.0, 0.0, 0.0),
        }
    }
}

/// `C_list<VERTEX_STRUCT>` (folded with `C_list<S_texture_slot>`, 0x2c-byte elements).
#[derive(Debug, Clone, PartialEq)]
pub struct VertexStructList {
    inner: CList<VertexStruct>,
}

impl Default for VertexStructList {
    fn default() -> Self {
        Self::new()
    }
}

impl VertexStructList {
    /// `C_list<VERTEX_STRUCT>::C_list<VERTEX_STRUCT>` (LS3DF.dll `0x1007b040`).
    ///
    /// Initializes an empty list with default `grow_size = 128 / 44 = 2`.
    pub fn new() -> Self {
        Self {
            inner: CList::with_grow_size(VERTEX_STRUCT_LIST_DEFAULT_GROW),
        }
    }

    pub fn grow_size(&self) -> usize {
        self.inner.grow_size()
    }

    pub fn size(&self) -> usize {
        self.inner.size()
    }

    pub fn is_empty(&self) -> bool {
        self.inner.is_empty()
    }

    pub fn reserved(&self) -> usize {
        self.inner.reserved()
    }

    pub fn push_back(&mut self, v: &VertexStruct) -> bool {
        self.inner.push_back(v)
    }

    pub fn get(&self, index: usize) -> Option<&VertexStruct> {
        self.inner.get(index)
    }
}

// ---------------------------------------------------------------------------
// 8. C_list<I3D_sound *>::find (0x508d0)
// ---------------------------------------------------------------------------

/// Sound handle list (`C_list<I3D_sound *>`, `ls3df.h` / `I3d_sector.h`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SoundPtrList {
    inner: CList<u32>,
}

impl Default for SoundPtrList {
    fn default() -> Self {
        Self::new()
    }
}

impl SoundPtrList {
    /// Creates an empty sound pointer list (`grow_size = 32`).
    pub fn new() -> Self {
        Self {
            inner: CList::with_grow_size(PTR_LIST_DEFAULT_GROW),
        }
    }

    /// `C_list<I3D_sound *>::find` (LS3DF.dll `0x100508d0`).
    ///
    /// Linearly scans active sound handles and returns `true` if `sound_id` is present.
    pub fn find(&self, sound_id: u32) -> bool {
        self.inner.find(&sound_id)
    }

    pub fn push_back(&mut self, sound_id: u32) -> bool {
        self.inner.push_back(&sound_id)
    }

    pub fn remove(&mut self, sound_id: u32) -> bool {
        self.inner.remove(&sound_id)
    }

    pub fn size(&self) -> usize {
        self.inner.size()
    }

    pub fn is_empty(&self) -> bool {
        self.inner.is_empty()
    }

    pub fn get(&self, index: usize) -> Option<u32> {
        self.inner.get(index).copied()
    }

    pub fn clear(&mut self) {
        self.inner.clear();
    }
}

// ---------------------------------------------------------------------------
// 9-15. Lightmap packing structs & lists (`lightmap.h`, `lightmap.cpp`, `I3d_internal.h`)
//   - C_list<OFFSET_STRUCT>::operator= (0x600d0)
//   - C_list<OFFSET_STRUCT>::reserve (0x61790)
//   - TEXBL_STRUCT::operator= (0x5ffd0)
//   - TEXBL_STRUCT::`vector deleting destructor' (0x5ff70)
//   - C_list<TEXBL_STRUCT>::~C_list (0x5fc90)
//   - C_list<TEXBL_STRUCT>::push_back(const TEXBL_STRUCT &) (0x5fcd0)
//   - C_list<TEXBL_STRUCT>::push_back(void) (0x60190)
// ---------------------------------------------------------------------------

/// Packed lightmap rectangle placement (`OFFSET_STRUCT`, `lightmap.h`, 0xc bytes).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct OffsetStruct {
    pub x: i32,
    pub y: i32,
    pub rotated: bool,
}

/// List of lightmap rectangle offsets (`C_list<OFFSET_STRUCT>`, `lightmap.h`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OffsetList {
    inner: CList<OffsetStruct>,
}

impl Default for OffsetList {
    fn default() -> Self {
        Self::new()
    }
}

impl OffsetList {
    /// Creates an empty offset list with default growth (`128 / 12 = 10`).
    pub fn new() -> Self {
        Self {
            inner: CList::with_grow_size(OFFSET_LIST_DEFAULT_GROW),
        }
    }

    /// `C_list<OFFSET_STRUCT>::reserve` (LS3DF.dll `0x10061790`, folded with `C_list<S_vector>::reserve`).
    pub fn reserve(&mut self, n: usize) -> bool {
        self.inner.reserve(n)
    }

    /// `C_list<OFFSET_STRUCT>::operator=` (LS3DF.dll `0x100600d0`).
    pub fn assign(&mut self, other: &OffsetList) -> bool {
        self.inner.assign_from(&other.inner)
    }

    pub fn push_back(&mut self, off: &OffsetStruct) -> bool {
        self.inner.push_back(off)
    }

    pub fn size(&self) -> usize {
        self.inner.size()
    }

    pub fn is_empty(&self) -> bool {
        self.inner.is_empty()
    }

    pub fn reserved(&self) -> usize {
        self.inner.reserved()
    }

    pub fn grow_size(&self) -> usize {
        self.inner.grow_size()
    }

    pub fn get(&self, index: usize) -> Option<&OffsetStruct> {
        self.inner.get(index)
    }

    pub fn clear(&mut self) {
        self.inner.clear();
    }
}

/// Shared lightmap texture block (`TEXBL_STRUCT`, `lightmap.cpp`, 0x28 bytes).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TexBlStruct {
    pub sx: i16,
    pub sy: i16,
    pub free_area: i32,
    pub lost_area: i32,
    pub first_rect_id: Option<u32>,
    pub last_rect_id: Option<u32>,
    pub offsets: OffsetList,
    pub texture_id: Option<u32>,
}

impl Default for TexBlStruct {
    fn default() -> Self {
        Self::new()
    }
}

impl TexBlStruct {
    /// Default constructor matching `TEXBL_STRUCT() : offsets(10) {}`.
    pub fn new() -> Self {
        Self {
            sx: 0,
            sy: 0,
            free_area: 0,
            lost_area: 0,
            first_rect_id: None,
            last_rect_id: None,
            offsets: OffsetList::new(),
            texture_id: None,
        }
    }

    /// Destroys member subobjects (`offsets.clear()`, matching `TEXBL_STRUCT::~TEXBL_STRUCT`).
    pub fn destroy(&mut self) {
        self.offsets.clear();
    }

    /// `TEXBL_STRUCT::operator=` (LS3DF.dll `0x1005ffd0`).
    ///
    /// Copies scalar fields and handles and deep-copies `offsets` via `OffsetList::assign`.
    pub fn assign(&mut self, rhs: &TexBlStruct) -> bool {
        if !self.offsets.assign(&rhs.offsets) {
            return false;
        }
        self.sx = rhs.sx;
        self.sy = rhs.sy;
        self.free_area = rhs.free_area;
        self.lost_area = rhs.lost_area;
        self.first_rect_id = rhs.first_rect_id;
        self.last_rect_id = rhs.last_rect_id;
        self.texture_id = rhs.texture_id;
        true
    }

    /// `TEXBL_STRUCT::`vector deleting destructor'` (LS3DF.dll `0x1005ff70`).
    ///
    /// - When `flags & DELETE_FLAG_VECTOR != 0`: destroys all elements in reverse order
    ///   (matching MSVC `eh vector destructor iterator`); if `DELETE_FLAG_FREE_HEAP` is
    ///   also set, releases the backing vector.
    /// - When `flags & DELETE_FLAG_VECTOR == 0`: destroys only element 0 (scalar delete);
    ///   if `DELETE_FLAG_FREE_HEAP` is set, releases the element storage.
    pub fn vector_deleting_destructor(items: &mut Vec<TexBlStruct>, flags: u32) -> DeleteReport {
        let vector_delete = (flags & DELETE_FLAG_VECTOR) != 0;
        let freed_heap = (flags & DELETE_FLAG_FREE_HEAP) != 0;
        let mut destroyed_count = 0usize;

        if vector_delete {
            for item in items.iter_mut().rev() {
                item.destroy();
                destroyed_count += 1;
            }
            if freed_heap {
                items.clear();
                items.shrink_to_fit();
            }
        } else {
            if let Some(first) = items.first_mut() {
                first.destroy();
                destroyed_count = 1;
            }
            if freed_heap && !items.is_empty() {
                items.remove(0);
            }
        }

        DeleteReport {
            destroyed_count,
            freed_heap,
            vector_delete,
        }
    }
}

/// Summary returned by `TexBlList::destroy`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct TexBlDestroyReport {
    pub blocks_destroyed: usize,
    pub offsets_cleared: usize,
}

/// Shared lightmap block list (`C_list<TEXBL_STRUCT>`, `lightmap.h` / `lightmap.cpp`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TexBlList {
    storage: Vec<TexBlStruct>,
    res_size: usize,
    used_size: usize,
    grow_size: usize,
}

impl Default for TexBlList {
    fn default() -> Self {
        Self::new()
    }
}

impl TexBlList {
    /// Creates an empty block list (`grow_size = 128 / 40 = 3`).
    pub fn new() -> Self {
        Self {
            storage: Vec::new(),
            res_size: 0,
            used_size: 0,
            grow_size: TEXBL_LIST_DEFAULT_GROW,
        }
    }

    fn grow_for_push(&mut self) -> bool {
        let new_res = match self.res_size.checked_add(self.grow_size.max(1)) {
            Some(v) if v <= MAX_LIST_CAPACITY => v,
            _ => return false,
        };
        let mut staged = Vec::new();
        if staged.try_reserve_exact(new_res).is_err() {
            return false;
        }
        staged.resize_with(new_res, TexBlStruct::new);
        let copy_len = self.used_size.min(self.storage.len());
        for (dst, src) in staged.iter_mut().zip(self.storage.iter()).take(copy_len) {
            if !dst.assign(src) {
                return false;
            }
        }
        // Destroy old array elements in reverse order as `delete[] array` does.
        let _ = TexBlStruct::vector_deleting_destructor(
            &mut self.storage,
            DELETE_FLAG_VECTOR | DELETE_FLAG_FREE_HEAP,
        );
        self.storage = staged;
        self.res_size = new_res;
        true
    }

    /// `C_list<TEXBL_STRUCT>::push_back(struct TEXBL_STRUCT const &)` (LS3DF.dll `0x1005fcd0`).
    pub fn push_back(&mut self, value: &TexBlStruct) -> bool {
        if self.used_size >= self.res_size && !self.grow_for_push() {
            return false;
        }
        if self.used_size >= self.storage.len() {
            return false;
        }
        let idx = self.used_size;
        if !self.storage[idx].assign(value) {
            return false;
        }
        self.used_size += 1;
        true
    }

    /// `C_list<TEXBL_STRUCT>::push_back(void)` (LS3DF.dll `0x10060190`).
    ///
    /// Appends a default-constructed `TexBlStruct` and returns a mutable reference to it.
    pub fn push_back_default(&mut self) -> Option<&mut TexBlStruct> {
        if self.used_size >= self.res_size && !self.grow_for_push() {
            return None;
        }
        if self.used_size >= self.storage.len() {
            return None;
        }
        let idx = self.used_size;
        self.used_size += 1;
        self.storage[idx] = TexBlStruct::new();
        self.storage.get_mut(idx)
    }

    /// `C_list<TEXBL_STRUCT>::~C_list<TEXBL_STRUCT>` (LS3DF.dll `0x1005fc90`).
    ///
    /// Runs `clear()`, invoking `TEXBL_STRUCT` vector deleting destructor across
    /// the allocated array and resetting `used_size` and `res_size` to zero.
    pub fn destroy(&mut self) -> TexBlDestroyReport {
        let offsets_cleared: usize = self.storage.iter().map(|b| b.offsets.size()).sum();
        let report = TexBlStruct::vector_deleting_destructor(
            &mut self.storage,
            DELETE_FLAG_VECTOR | DELETE_FLAG_FREE_HEAP,
        );
        self.used_size = 0;
        self.res_size = 0;
        TexBlDestroyReport {
            blocks_destroyed: report.destroyed_count,
            offsets_cleared,
        }
    }

    pub fn size(&self) -> usize {
        self.used_size
    }

    pub fn is_empty(&self) -> bool {
        self.used_size == 0
    }

    pub fn reserved(&self) -> usize {
        self.res_size
    }

    pub fn get(&self, index: usize) -> Option<&TexBlStruct> {
        if index < self.used_size {
            self.storage.get(index)
        } else {
            None
        }
    }
}

impl Drop for TexBlList {
    fn drop(&mut self) {
        let _ = self.destroy();
    }
}

// ---------------------------------------------------------------------------
// 16 & 17. Render list destructors (`render_lists.h`)
//   - ADD_FG_HELP_STRUCT::~ADD_FG_HELP_STRUCT (0x61da0)
//   - PARTICLE_HLP_STRUCT::~PARTICLE_HLP_STRUCT (0x61e00)
// ---------------------------------------------------------------------------

/// Face-group render queue item (`RENDER_FG_HELP_STRUCT`, `render_lists.h`, 0x20 bytes).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct RenderFgHelpStruct {
    pub vis_id: u32,
    pub sort_value: u32,
    pub clip: u32,
    pub first: i32,
    pub fg_id: u32,
    pub sector_id: u32,
    pub texture_id: u32,
    pub env_texture_or_num: u32,
}

/// Face-group collection queue (`ADD_FG_HELP_STRUCT`, `render_lists.h`).
#[derive(Debug, Clone, PartialEq)]
pub struct AddFgHelpStruct {
    pub cam_pos: Vec3,
    pub unknown_0c: u32,
    pub camera_id: Option<u32>,
    pub sector_id: Option<u32>,
    pub scene_id: Option<u32>,
    pub fgroups: CList<RenderFgHelpStruct>,
    pub sort: SortListI32,
    pub num_opaque: i32,
    pub num_transparent: i32,
}

impl Default for AddFgHelpStruct {
    fn default() -> Self {
        Self::new()
    }
}

impl AddFgHelpStruct {
    /// Constructs a new queue matching `ADD_FG_HELP_STRUCT() : fgroups(0x400)`.
    pub fn new() -> Self {
        Self {
            cam_pos: Vec3::default(),
            unknown_0c: 0,
            camera_id: None,
            sector_id: None,
            scene_id: None,
            fgroups: CList::with_grow_size(ADD_FG_DEFAULT_GROW),
            sort: SortListI32::new(),
            num_opaque: 0,
            num_transparent: 0,
        }
    }

    /// Empties queued items without freeing storage (`ADD_FG_HELP_STRUCT::Clear`).
    pub fn clear(&mut self) {
        self.num_opaque = 0;
        self.num_transparent = 0;
        self.fgroups.reset();
        self.sort.clear();
    }

    /// `ADD_FG_HELP_STRUCT::~ADD_FG_HELP_STRUCT` (LS3DF.dll `0x10061da0`).
    ///
    /// Destroys member lists in reverse declaration order (`sort`, then `fgroups`),
    /// freeing backing allocations and zeroing counts.
    pub fn destroy(&mut self) {
        self.sort.destroy();
        self.fgroups.clear();
        self.num_opaque = 0;
        self.num_transparent = 0;
    }
}

impl Drop for AddFgHelpStruct {
    fn drop(&mut self) {
        self.destroy();
    }
}

/// Queued particle entry (`S_particle_item`, `render_lists.h`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ParticleItem {
    pub vis_id: u32,
    pub sort_value: u32,
}

/// Particle render queue (`PARTICLE_HLP_STRUCT`, `render_lists.h`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParticleHelpStruct {
    pub visuals: CList<ParticleItem>,
    pub sort: SortListI32,
    pub unknown_1c: u32,
}

impl Default for ParticleHelpStruct {
    fn default() -> Self {
        Self::new()
    }
}

impl ParticleHelpStruct {
    /// Constructs a new particle queue matching `PARTICLE_HLP_STRUCT() : visuals(0x2000)`.
    pub fn new() -> Self {
        Self {
            visuals: CList::with_grow_size(PARTICLE_HLP_DEFAULT_GROW),
            sort: SortListI32::new(),
            unknown_1c: 0,
        }
    }

    /// Empties queued particles without freeing backing storage (`Clear`).
    pub fn clear(&mut self) {
        self.visuals.reset();
        self.sort.clear();
    }

    /// `PARTICLE_HLP_STRUCT::~PARTICLE_HLP_STRUCT` (LS3DF.dll `0x10061e00`).
    ///
    /// Destroys `sort`, then `visuals`, releasing all backing storage.
    pub fn destroy(&mut self) {
        self.sort.destroy();
        self.visuals.clear();
    }
}

impl Drop for ParticleHelpStruct {
    fn drop(&mut self) {
        self.destroy();
    }
}

// ---------------------------------------------------------------------------
// 18-26. I3D Frame/Visual/Scene/Sector/Shadow/SingleMesh Destructors
//   - I3D_part_base::~I3D_part_base (0x40760)
//   - I3D_part_base::`scalar deleting destructor' (0x40740)
//   - I3D_part_element::`scalar deleting destructor' (0x3fbe0)
//   - I3D_projector::`scalar deleting destructor' (0x45fe0)
//   - I3D_scene::`scalar deleting destructor' (0x48eb0)
//   - I3D_sector::`scalar deleting destructor' (0x4ee60)
//   - I3D_shadow::`scalar deleting destructor' (0x50b70)
//   - I3D_shadow_visual::`scalar deleting destructor' (0x52e70)
//   - I3D_singlemesh::`scalar deleting destructor' (0x54290)
// ---------------------------------------------------------------------------

/// Vertex/index buffer block handle (`COMPLETE_VB_STRUCT` / `COMPLETE_IB_STRUCT`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct BufferBlockHandle {
    pub buffer_id: u32,
    pub gpu_handle: u32,
    pub base: i32,
}

impl BufferBlockHandle {
    pub fn is_allocated(&self) -> bool {
        self.buffer_id != 0 || self.gpu_handle != 0
    }

    pub fn free(&mut self) -> bool {
        let was_allocated = self.is_allocated();
        self.buffer_id = 0;
        self.gpu_handle = 0;
        self.base = 0;
        was_allocated
    }
}

/// Particle base visual (`I3D_part_base`, `I3d_particle.h`).
#[derive(Debug, Clone, PartialEq)]
pub struct I3dPartBase {
    pub id: u32,
    pub sort_group: u16,
    pub part_flags: u32,
    pub color: Vec3,
    pub billboard: bool,
    pub sector_id: Option<u32>,
    pub mesh_id: Option<u32>,
    pub destroyed: bool,
}

impl Default for I3dPartBase {
    fn default() -> Self {
        Self {
            id: 0,
            sort_group: 0,
            part_flags: 0x104, // PARTF_UNKNOWN_100 | PARTF_ADD
            color: Vec3::new(1.0, 1.0, 1.0),
            billboard: true,
            sector_id: None,
            mesh_id: None,
            destroyed: false,
        }
    }
}

impl I3dPartBase {
    /// `I3D_part_base::~I3D_part_base` (LS3DF.dll `0x10040760`).
    ///
    /// Chains to `I3D_billboard::~I3D_billboard` / `I3D_object::~I3D_object`,
    /// releasing its mesh reference and detaching its lighting sector.
    pub fn destroy(&mut self) {
        self.sector_id = None;
        self.mesh_id = None;
        self.destroyed = true;
    }

    /// `I3D_part_base::`scalar deleting destructor'` (LS3DF.dll `0x10040740`).
    pub fn scalar_deleting_destructor(&mut self, flags: u32) -> DeleteReport {
        self.destroy();
        DeleteReport {
            destroyed_count: 1,
            freed_heap: (flags & DELETE_FLAG_FREE_HEAP) != 0,
            vector_delete: false,
        }
    }
}

/// Emitter element registry referenced by `I3D_part_element::~I3D_part_element`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct EmitorElements {
    pub elements: CList<u32>,
}

impl EmitorElements {
    pub fn new() -> Self {
        Self {
            elements: CList::with_grow_size(PTR_LIST_DEFAULT_GROW),
        }
    }

    pub fn add(&mut self, element_id: u32) -> bool {
        self.elements.push_back(&element_id)
    }

    pub fn remove(&mut self, element_id: u32) -> bool {
        self.elements.remove(&element_id)
    }

    pub fn contains(&self, element_id: u32) -> bool {
        self.elements.find(&element_id)
    }
}

/// Emitter particle element (`I3D_part_element`, `I3d_particle.h` / `I3d_particle.cpp`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct I3dPartElement {
    pub base: I3dPartBase,
    pub emitor_id: Option<u32>,
    pub life: u32,
    pub life_max: i32,
    pub age: i32,
    pub speed: f32,
}

impl I3dPartElement {
    /// `I3D_part_element::`scalar deleting destructor'` (LS3DF.dll `0x1003fbe0`).
    ///
    /// Runs `~I3D_part_element()` (removing `self.base.id` from its owning
    /// emitter's `elements` list if attached), chains to `I3D_part_base::destroy`,
    /// and honors the scalar heap-free flag.
    pub fn scalar_deleting_destructor(
        &mut self,
        emitor: Option<&mut EmitorElements>,
        flags: u32,
    ) -> DeleteReport {
        if self.emitor_id.is_some() {
            if let Some(em) = emitor {
                em.remove(self.base.id);
            }
            self.emitor_id = None;
        }
        self.base.destroy();
        DeleteReport {
            destroyed_count: 1,
            freed_heap: (flags & DELETE_FLAG_FREE_HEAP) != 0,
            vector_delete: false,
        }
    }
}

/// Shadow / projector receiver vertex (`S_shadow_vertex`, `render_lists.h`).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct ShadowVertex {
    pub pos: Vec3,
    pub color: u32,
    pub u: f32,
    pub v: f32,
}

/// Resource release log recorded by projector/scene/sector/shadow destructors.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct TeardownEvents {
    pub released_textures: Vec<u32>,
    pub released_materials: Vec<u32>,
    pub released_frames: Vec<u32>,
    pub released_sectors: Vec<u32>,
    pub freed_vbs: usize,
    pub freed_ibs: usize,
}

/// Texture projector visual (`I3D_projector`, `I3d_projector.h` / `I3d_projector.cpp`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct I3dProjector {
    pub texture_id: Option<u32>,
    pub material_id: Option<u32>,
    pub verts: Vec<ShadowVertex>,
    pub faces: Vec<u16>,
    pub rfg: Vec<RenderFgHelpStruct>,
    pub vb: BufferBlockHandle,
    pub ib: BufferBlockHandle,
    pub destroyed: bool,
}

impl I3dProjector {
    /// `I3D_projector::`scalar deleting destructor'` (LS3DF.dll `0x10045fe0`).
    ///
    /// Mirrors `I3D_projector::~I3D_projector` (`I3d_projector.cpp:93-104`):
    /// releases `texture`, releases `material`, frees `verts`/`faces`/`rfg`,
    /// frees `vb` and `ib`, and reports heap-free status.
    pub fn scalar_deleting_destructor(
        &mut self,
        events: &mut TeardownEvents,
        flags: u32,
    ) -> DeleteReport {
        if let Some(tex) = self.texture_id.take() {
            events.released_textures.push(tex);
        }
        if let Some(mat) = self.material_id.take() {
            events.released_materials.push(mat);
        }
        self.verts.clear();
        self.verts.shrink_to_fit();
        self.faces.clear();
        self.faces.shrink_to_fit();
        self.rfg.clear();
        self.rfg.shrink_to_fit();
        if self.vb.free() {
            events.freed_vbs += 1;
        }
        if self.ib.free() {
            events.freed_ibs += 1;
        }
        self.destroyed = true;
        DeleteReport {
            destroyed_count: 1,
            freed_heap: (flags & DELETE_FLAG_FREE_HEAP) != 0,
            vector_delete: false,
        }
    }
}

/// Shared weather/driver state updated by `I3D_scene::~I3D_scene`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SceneDriverGlobals {
    pub ws_ref_cnt: i32,
    pub snow_texture_id: Option<u32>,
    pub ws_vb: BufferBlockHandle,
    pub scenes: CList<u32>,
    pub active_areas_cleared: bool,
    pub driver_sectors_cleared: bool,
    pub unused_buffers_discarded: bool,
}

/// 3D scene root (`I3D_scene`, `I3d_scene.h` / `I3d_scene.cpp`).
#[derive(Debug, Clone, PartialEq)]
pub struct I3dScene {
    pub scene_id: u32,
    pub current_camera_id: Option<u32>,
    pub primary_sector_id: Option<u32>,
    pub backdrop_sector_id: Option<u32>,
    pub omni_sector_id: Option<u32>,
    pub near_sector_id: Option<u32>,
    pub listener: Option<Isnd3dListener>,
    pub has_ipol_set: bool,
    pub tick_frames: CList<u32>,
    pub shadows: CList<u32>,
    pub mirrors: CList<u32>,
    pub owned_frames: CList<u32>,
    pub lensflares: CList<u32>,
    pub ws_elements: WeList,
    pub ws_dummies: DummyList,
    pub closed: bool,
    pub destroyed: bool,
}

impl Default for I3dScene {
    fn default() -> Self {
        Self::new(0)
    }
}

impl I3dScene {
    pub fn new(scene_id: u32) -> Self {
        Self {
            scene_id,
            current_camera_id: None,
            primary_sector_id: None,
            backdrop_sector_id: None,
            omni_sector_id: None,
            near_sector_id: None,
            listener: None,
            has_ipol_set: false,
            tick_frames: CList::with_grow_size(PTR_LIST_DEFAULT_GROW),
            shadows: CList::with_grow_size(PTR_LIST_DEFAULT_GROW),
            mirrors: CList::with_grow_size(PTR_LIST_DEFAULT_GROW),
            owned_frames: CList::with_grow_size(PTR_LIST_DEFAULT_GROW),
            lensflares: CList::with_grow_size(PTR_LIST_DEFAULT_GROW),
            ws_elements: WeList::new(),
            ws_dummies: DummyList::new(),
            closed: false,
            destroyed: false,
        }
    }

    /// Faithful `I3D_scene::Close` cleanup step invoked at the start of `~I3D_scene`.
    pub fn close(&mut self, globals: &mut SceneDriverGlobals, events: &mut TeardownEvents) {
        globals.active_areas_cleared = true;
        for idx in (0..self.lensflares.size()).rev() {
            if let Some(&lf) = self.lensflares.get(idx) {
                events.released_frames.push(lf);
            }
        }
        self.lensflares.clear();
        globals.driver_sectors_cleared = true;
        self.tick_frames.clear();
        self.has_ipol_set = false;
        for idx in 0..self.owned_frames.size() {
            if let Some(&frm) = self.owned_frames.get(idx) {
                events.released_frames.push(frm);
            }
        }
        self.owned_frames.reset();
        globals.unused_buffers_discarded = true;
        self.shadows.reset();
        self.closed = true;
    }

    /// `I3D_scene::`scalar deleting destructor'` (LS3DF.dll `0x10048eb0`).
    ///
    /// Mirrors `I3D_scene::~I3D_scene` (`I3d_scene.cpp:180-209`):
    /// calls `Close()`, releases active camera and all four built-in sectors,
    /// destroys the 3D listener, decrements `WSRefCnt` (releasing `pSnowTexture`
    /// and `WSComplVBStr` when `<= 0`), removes the scene from `pI3DDriver->scenes`,
    /// clears member lists, and honors the scalar heap-free flag.
    pub fn scalar_deleting_destructor(
        &mut self,
        globals: &mut SceneDriverGlobals,
        events: &mut TeardownEvents,
        flags: u32,
    ) -> DeleteReport {
        self.close(globals, events);
        if let Some(cam) = self.current_camera_id.take() {
            events.released_frames.push(cam);
        }
        if let Some(s) = self.primary_sector_id.take() {
            events.released_sectors.push(s);
        }
        if let Some(s) = self.backdrop_sector_id.take() {
            events.released_sectors.push(s);
        }
        if let Some(s) = self.omni_sector_id.take() {
            events.released_sectors.push(s);
        }
        if let Some(s) = self.near_sector_id.take() {
            events.released_sectors.push(s);
        }
        if let Some(mut listener) = self.listener.take() {
            listener.destroy();
        }
        globals.ws_ref_cnt = globals.ws_ref_cnt.saturating_sub(1);
        if globals.ws_ref_cnt <= 0 {
            if let Some(snow_tex) = globals.snow_texture_id.take() {
                events.released_textures.push(snow_tex);
            }
            if globals.ws_vb.free() {
                events.freed_vbs += 1;
            }
        }
        globals.scenes.remove(&self.scene_id);
        self.ws_dummies.clear();
        self.ws_elements.clear();
        self.owned_frames.clear();
        self.mirrors.clear();
        self.shadows.clear();
        self.destroyed = true;
        DeleteReport {
            destroyed_count: 1,
            freed_heap: (flags & DELETE_FLAG_FREE_HEAP) != 0,
            vector_delete: false,
        }
    }
}

/// External side effects recorded by `I3D_sector::~I3D_sector`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SectorTeardownContext {
    pub sector_version: i32,
    pub detached_from_scene_ring: bool,
    pub detached_occluder_id: Option<u32>,
    pub unlinked_lights: Vec<u32>,
    pub deleted_sounds: Vec<u32>,
    pub deleted_portals: Vec<u32>,
    pub disconnected_incoming_portals: Vec<u32>,
}

/// Spatial sector (`I3D_sector`, `I3d_sector.h` / `I3d_sector.cpp`).
#[derive(Debug, Clone, PartialEq)]
pub struct I3dSector {
    pub sector_id: u32,
    pub scene_id: Option<u32>,
    pub occluder_id: Option<u32>,
    pub lights: CList<u32>,
    pub sounds: SoundPtrList,
    pub planes: Vec<Plane>,
    pub portals: CList<u32>,
    pub portals_in: CList<u32>,
    pub verts: Vec<Vec3>,
    pub faces: Vec<u16>,
    pub destroyed: bool,
}

impl Default for I3dSector {
    fn default() -> Self {
        Self::new(0)
    }
}

impl I3dSector {
    pub fn new(sector_id: u32) -> Self {
        Self {
            sector_id,
            scene_id: None,
            occluder_id: None,
            lights: CList::with_grow_size(PTR_LIST_DEFAULT_GROW),
            sounds: SoundPtrList::new(),
            planes: Vec::new(),
            portals: CList::with_grow_size(PTR_LIST_DEFAULT_GROW),
            portals_in: CList::with_grow_size(PTR_LIST_DEFAULT_GROW),
            verts: Vec::new(),
            faces: Vec::new(),
            destroyed: false,
        }
    }

    /// `I3D_sector::`scalar deleting destructor'` (LS3DF.dll `0x1004ee60`).
    ///
    /// Mirrors `I3D_sector::~I3D_sector` (`I3d_sector.cpp:130-162`):
    /// increments `sectorVersion`, detaches from scene ring and hull occluder,
    /// unlinks all lights, deletes all sounds, frees hull planes, deletes outgoing
    /// portals, disconnects incoming portals, frees hull vertices/faces, and
    /// honors the scalar heap-free flag.
    pub fn scalar_deleting_destructor(
        &mut self,
        ctx: &mut SectorTeardownContext,
        flags: u32,
    ) -> DeleteReport {
        ctx.sector_version = ctx.sector_version.wrapping_add(1);
        if self.scene_id.take().is_some() {
            ctx.detached_from_scene_ring = true;
        }
        if let Some(occl) = self.occluder_id.take() {
            ctx.detached_occluder_id = Some(occl);
        }
        for i in 0..self.lights.size() {
            if let Some(&light_id) = self.lights.get(i) {
                ctx.unlinked_lights.push(light_id);
            }
        }
        self.lights.clear();
        while !self.sounds.is_empty() {
            if let Some(snd_id) = self.sounds.get(0) {
                ctx.deleted_sounds.push(snd_id);
                if !self.sounds.remove(snd_id) {
                    break;
                }
            } else {
                break;
            }
        }
        self.sounds.clear();
        self.planes.clear();
        self.planes.shrink_to_fit();
        for i in 0..self.portals.size() {
            if let Some(&portal_id) = self.portals.get(i) {
                ctx.deleted_portals.push(portal_id);
            }
        }
        self.portals.clear();
        for i in 0..self.portals_in.size() {
            if let Some(&portal_id) = self.portals_in.get(i) {
                ctx.disconnected_incoming_portals.push(portal_id);
            }
        }
        self.portals_in.clear();
        self.verts.clear();
        self.verts.shrink_to_fit();
        self.faces.clear();
        self.faces.shrink_to_fit();
        self.destroyed = true;
        DeleteReport {
            destroyed_count: 1,
            freed_heap: (flags & DELETE_FLAG_FREE_HEAP) != 0,
            vector_delete: false,
        }
    }
}

/// Shadow receiver visual (`I3D_shadow_visual`, `I3d_shadow_visual.h` / `I3d_shadow.cpp`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct I3dShadowVisual {
    pub shadow_id: Option<u32>,
    pub verts: Vec<ShadowVertex>,
    pub faces: Vec<u16>,
    pub vb: BufferBlockHandle,
    pub ib: BufferBlockHandle,
    pub destroyed: bool,
}

impl I3dShadowVisual {
    /// `I3D_shadow_visual::`scalar deleting destructor'` (LS3DF.dll `0x10052e70`).
    ///
    /// Mirrors `I3D_shadow_visual::~I3D_shadow_visual` (`I3d_shadow.cpp:814-820`):
    /// frees `verts`, `faces`, `vb`, and `ib`.
    pub fn scalar_deleting_destructor(
        &mut self,
        events: &mut TeardownEvents,
        flags: u32,
    ) -> DeleteReport {
        self.verts.clear();
        self.verts.shrink_to_fit();
        self.faces.clear();
        self.faces.shrink_to_fit();
        if self.vb.free() {
            events.freed_vbs += 1;
        }
        if self.ib.free() {
            events.freed_ibs += 1;
        }
        self.destroyed = true;
        DeleteReport {
            destroyed_count: 1,
            freed_heap: (flags & DELETE_FLAG_FREE_HEAP) != 0,
            vector_delete: false,
        }
    }
}

/// Frame tracked by an `I3D_shadow` (`S_shadow_frame`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ShadowBoundFrame {
    pub frame_id: u32,
    pub frm_flags: u32,
    pub num_verts: i32,
}

/// Global shadow teardown context for `I3D_shadow::~I3D_shadow`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ShadowTeardownContext {
    pub global_shadow_list: CList<u32>,
    pub removed_from_scene: Option<u32>,
    pub released_def_id: Option<u32>,
    pub released_texture_id: Option<u32>,
    pub released_visual_id: Option<u32>,
    pub cleared_frame_ids: Vec<u32>,
}

/// Cast shadow frame (`I3D_shadow`, `I3d_shadow.h` / `I3d_shadow.cpp`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct I3dShadow {
    pub shadow_id: u32,
    pub def_id: Option<u32>,
    pub scene_id: Option<u32>,
    pub visual_id: Option<u32>,
    pub texture_id: Option<u32>,
    pub frames: Vec<ShadowBoundFrame>,
    pub verts: Vec<Vec3>,
    pub points: Vec<f32>,
    pub faces: Vec<u16>,
    pub shd_flags: u32,
    pub verts_count: i32,
    pub lights_count: i32,
    pub destroyed: bool,
}

impl I3dShadow {
    /// Mirrors `I3D_shadow::Close` (`I3d_shadow.cpp:325-352`).
    pub fn close(&mut self, ctx: &mut ShadowTeardownContext) {
        for frame in &mut self.frames {
            frame.frm_flags &= !FRMFLAGS_SHADOW;
            ctx.cleared_frame_ids.push(frame.frame_id);
        }
        self.frames.clear();
        self.frames.shrink_to_fit();
        if let Some(def) = self.def_id.take() {
            ctx.released_def_id = Some(def);
        }
        self.verts.clear();
        self.verts.shrink_to_fit();
        self.points.clear();
        self.points.shrink_to_fit();
        self.faces.clear();
        self.faces.shrink_to_fit();
        if let Some(tex) = self.texture_id.take() {
            ctx.released_texture_id = Some(tex);
        }
        self.shd_flags = 0;
        self.verts_count = -1;
        self.lights_count = -1;
    }

    /// `I3D_shadow::`scalar deleting destructor'` (LS3DF.dll `0x10050b70`).
    ///
    /// Mirrors `I3D_shadow::~I3D_shadow` (`I3d_shadow.cpp:80-88`):
    /// calls `Close()`, removes from its scene if attached, releases its
    /// `I3D_shadow_visual`, removes from `globalShadowList`, and honors the
    /// scalar heap-free flag.
    pub fn scalar_deleting_destructor(
        &mut self,
        ctx: &mut ShadowTeardownContext,
        flags: u32,
    ) -> DeleteReport {
        self.close(ctx);
        if let Some(scene) = self.scene_id.take() {
            ctx.removed_from_scene = Some(scene);
        }
        if let Some(vis) = self.visual_id.take() {
            ctx.released_visual_id = Some(vis);
        }
        ctx.global_shadow_list.remove(&self.shadow_id);
        self.destroyed = true;
        DeleteReport {
            destroyed_count: 1,
            freed_heap: (flags & DELETE_FLAG_FREE_HEAP) != 0,
            vector_delete: false,
        }
    }
}

/// Skinned mesh LOD slot (`SMeshLod`, `I3d_singlemesh.h`).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SinglemeshLod {
    pub def_id: Option<u32>,
    pub vb_skin: BufferBlockHandle,
    pub joints_changed: u32,
}

/// Joint reference tracked by `I3D_singlemesh`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct SinglemeshJointRef {
    pub joint_id: u32,
    pub attached_singlemesh: Option<u32>,
}

/// Teardown summary for `I3D_singlemesh::~I3D_singlemesh`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SinglemeshTeardownContext {
    pub detached_joints: Vec<u32>,
    pub released_defs: Vec<u32>,
    pub freed_skin_vbs: usize,
    pub destroyed_lods: usize,
}

/// Skinned singlemesh visual (`I3D_singlemesh`, `I3d_singlemesh.h` / `I3d_singlemesh.cpp`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct I3dSinglemesh {
    pub id: u32,
    pub joints: Vec<SinglemeshJointRef>,
    pub lods: Vec<Option<SinglemeshLod>>,
    pub destroyed: bool,
}

impl Default for I3dSinglemesh {
    fn default() -> Self {
        Self::new(0)
    }
}

impl I3dSinglemesh {
    pub fn new(id: u32) -> Self {
        Self {
            id,
            joints: Vec::new(),
            lods: vec![None; I3D_MAX_LODS],
            destroyed: false,
        }
    }

    /// `I3D_singlemesh::`scalar deleting destructor'` (LS3DF.dll `0x10054290`).
    ///
    /// Mirrors `I3D_singlemesh::~I3D_singlemesh` (`I3d_singlemesh.cpp:47-58`):
    /// clears `singlemesh = NULL` on every attached joint, frees `joints`,
    /// destroys all `I3D_MAX_LODS` (`10`) LOD slots and zeroes the LOD table.
    pub fn scalar_deleting_destructor(
        &mut self,
        ctx: &mut SinglemeshTeardownContext,
        flags: u32,
    ) -> DeleteReport {
        for joint in &mut self.joints {
            if joint.attached_singlemesh.is_some() {
                joint.attached_singlemesh = None;
                ctx.detached_joints.push(joint.joint_id);
            }
        }
        self.joints.clear();
        self.joints.shrink_to_fit();

        let lod_slots = self.lods.len().min(I3D_MAX_LODS);
        for slot in &mut self.lods[..lod_slots] {
            if let Some(mut lod) = slot.take() {
                if let Some(def_id) = lod.def_id.take() {
                    ctx.released_defs.push(def_id);
                }
                if lod.vb_skin.free() {
                    ctx.freed_skin_vbs += 1;
                }
                ctx.destroyed_lods += 1;
            }
        }
        self.destroyed = true;
        DeleteReport {
            destroyed_count: 1,
            freed_heap: (flags & DELETE_FLAG_FREE_HEAP) != 0,
            vector_delete: false,
        }
    }
}

// ---------------------------------------------------------------------------
// 27. BreBre::BreBre (0x6b450) - Engine startup & globals (`Globals.cpp`)
// ---------------------------------------------------------------------------

/// Engine startup/shutdown guard (`BreBre`, `IGraph/Globals.cpp`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BreBre {
    pub log_cleared: bool,
    pub log_lines: Vec<String>,
    pub timer_frequency: u32,
    pub global_igraph_alive: bool,
    pub i3d_driver_alive: bool,
    pub isnd_driver_alive: bool,
    pub shutdown_order: Vec<&'static str>,
}

impl Default for BreBre {
    fn default() -> Self {
        Self::new(3_579_545)
    }
}

impl BreBre {
    /// `BreBre::BreBre` (LS3DF.dll `0x1006b450`).
    ///
    /// Mirrors `Globals.cpp:59-74`:
    /// 1. Clears the debug log (`dbgClear()`).
    /// 2. Logs `"LS3D Engine V3.95.1\t\t\tJun 24 2003    GetVer:395\n"`.
    /// 3. Computes `timer_frequency = ((perf_freq as u32) << 4) / 1_000_000`,
    ///    clamping zero to `1` (ticks per 16 microseconds).
    /// 4. Allocates `pGlobalIGraph`, `pI3DDriver`, and `pISndDriver` in order.
    pub fn new(perf_counter_frequency: u64) -> Self {
        let banner = format!(
            "LS3D Engine V3.95.1\t\t\t{}    GetVer:{}\n",
            ENGINE_BUILD_DATE, ENGINE_VERSION
        );
        let low32 = perf_counter_frequency as u32;
        let scaled = low32.wrapping_shl(4) / 1_000_000;
        let timer_frequency = if scaled == 0 { 1 } else { scaled };

        Self {
            log_cleared: true,
            log_lines: vec![banner],
            timer_frequency,
            global_igraph_alive: true,
            i3d_driver_alive: true,
            isnd_driver_alive: true,
            shutdown_order: Vec::new(),
        }
    }

    /// Mirrors `BreBre::~BreBre` (`Globals.cpp:76-84`): deletes `pI3DDriver`,
    /// then `pGlobalIGraph`, then `pISndDriver`.
    pub fn shutdown(&mut self) {
        if self.i3d_driver_alive {
            self.i3d_driver_alive = false;
            self.shutdown_order.push("pI3DDriver");
        }
        if self.global_igraph_alive {
            self.global_igraph_alive = false;
            self.shutdown_order.push("pGlobalIGraph");
        }
        if self.isnd_driver_alive {
            self.isnd_driver_alive = false;
            self.shutdown_order.push("pISndDriver");
        }
    }
}

// ---------------------------------------------------------------------------
// 28-31. ISound lifecycle & EAX initialization
//   - ISND_3Dlistener::~ISND_3Dlistener (0x7b0a0)
//   - ISND_3Dsound::`scalar deleting destructor' (0x7b390)
//   - ISND_driver::InitEAX (0x7bc10)
//   - ISND_sound::`scalar deleting destructor' (0x7c910)
// ---------------------------------------------------------------------------

/// DirectSound 3D listener snapshot (`DS3DLISTENER`, `IS_3Dlistener.cpp`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Ds3dListenerData {
    pub dw_size: u32,
    pub position: Vec3,
    pub velocity: Vec3,
    pub orient_front: Vec3,
    pub orient_top: Vec3,
    pub distance_factor: f32,
    pub doppler_factor: f32,
    pub rolloff_factor: f32,
}

impl Default for Ds3dListenerData {
    fn default() -> Self {
        Self {
            dw_size: 64,
            position: Vec3::default(),
            velocity: Vec3::default(),
            orient_front: Vec3::default(),
            orient_top: Vec3::default(),
            distance_factor: 1.0,
            doppler_factor: 1.0,
            rolloff_factor: 1.0,
        }
    }
}

/// DirectSound 3D listener (`ISND_3Dlistener`, `IS_3Dlistener.cpp`).
#[derive(Debug, Clone, PartialEq)]
pub struct Isnd3dListener {
    pub ref_count: i32,
    pub ds_data: Ds3dListenerData,
    pub destroyed: bool,
}

impl Default for Isnd3dListener {
    fn default() -> Self {
        Self::new()
    }
}

impl Isnd3dListener {
    pub fn new() -> Self {
        Self {
            ref_count: 1,
            ds_data: Ds3dListenerData::default(),
            destroyed: false,
        }
    }

    /// `ISND_3Dlistener::~ISND_3Dlistener` (LS3DF.dll `0x1007b0a0`).
    ///
    /// Non-virtual destructor matching `IS_3Dlistener.cpp:20-22` (does not
    /// release the driver's shared `ds_listener8`, only completes listener teardown).
    pub fn destroy(&mut self) {
        self.destroyed = true;
    }
}

/// Hardware 3D channel registry manipulated by `ISND_sound::Stop` / `Close`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SoundChannelState {
    pub max_hw_channels: i32,
    pub driver_create_flags: u32,
    pub active_channel_sounds: CList<u32>,
    pub terminated_channel_sounds: CList<u32>,
    pub stopped_buffers: Vec<u32>,
    pub released_buffers: Vec<u32>,
    pub released_3d_buffers: Vec<u32>,
    pub released_sources: Vec<u32>,
}

impl SoundChannelState {
    pub fn new(max_hw_channels: i32, driver_create_flags: u32) -> Self {
        Self {
            max_hw_channels,
            driver_create_flags,
            active_channel_sounds: CList::with_grow_size(64),
            terminated_channel_sounds: CList::with_grow_size(512),
            stopped_buffers: Vec::new(),
            released_buffers: Vec::new(),
            released_3d_buffers: Vec::new(),
            released_sources: Vec::new(),
        }
    }
}

/// Playing sound instance (`ISND_sound`, `ISound.h` / `IS_sound.cpp`).
#[derive(Debug, Clone, PartialEq)]
pub struct IsndSound {
    pub sound_id: u32,
    pub ref_count: i32,
    pub buffer_id: Option<u32>,
    pub source_id: Option<u32>,
    pub flags: u32,
    pub freq_mult: f32,
    pub volume: f32,
    pub destroyed: bool,
}

impl Default for IsndSound {
    fn default() -> Self {
        Self::new(0)
    }
}

impl IsndSound {
    pub fn new(sound_id: u32) -> Self {
        Self {
            sound_id,
            ref_count: 1,
            buffer_id: None,
            source_id: None,
            flags: 0,
            freq_mult: 1.0,
            volume: 1.0,
            destroyed: false,
        }
    }

    /// Mirrors `ISND_sound::Stop` (`IS_sound.cpp:336-359`).
    pub fn stop(&mut self, state: &mut SoundChannelState) -> bool {
        let Some(buf) = self.buffer_id else {
            return false;
        };
        state.stopped_buffers.push(buf);
        let hw_managed = state.max_hw_channels > 0
            && (state.driver_create_flags & ISNDINIT_EAX) != 0
            && (state.driver_create_flags & ISNDINIT_NOHWCHANNELS) == 0
            && (self.flags & ISND_SYSMEM) == 0;
        if hw_managed {
            state.active_channel_sounds.remove(&self.sound_id);
            state.terminated_channel_sounds.remove(&self.sound_id);
        }
        true
    }

    /// Mirrors `ISND_sound::Close` (`IS_sound.cpp:202-214`).
    pub fn close(&mut self, state: &mut SoundChannelState) {
        let _ = self.stop(state);
        if let Some(buf) = self.buffer_id.take() {
            state.released_buffers.push(buf);
        }
        if let Some(src) = self.source_id.take() {
            state.released_sources.push(src);
        }
    }

    /// `ISND_sound::`scalar deleting destructor'` (LS3DF.dll `0x1007c910`).
    ///
    /// Calls `~ISND_sound()` -> `Close()` and honors the scalar heap-free flag.
    pub fn scalar_deleting_destructor(
        &mut self,
        state: &mut SoundChannelState,
        flags: u32,
    ) -> DeleteReport {
        self.close(state);
        self.destroyed = true;
        DeleteReport {
            destroyed_count: 1,
            freed_heap: (flags & DELETE_FLAG_FREE_HEAP) != 0,
            vector_delete: false,
        }
    }
}

/// 3D sound instance (`ISND_3Dsound`, `ISound.h` / `IS_3Dsound.cpp`).
#[derive(Debug, Clone, PartialEq)]
pub struct Isnd3dSound {
    pub base: IsndSound,
    pub is3d_init: bool,
    pub buffer_3d_id: Option<u32>,
}

impl Default for Isnd3dSound {
    fn default() -> Self {
        Self::new(0)
    }
}

impl Isnd3dSound {
    pub fn new(sound_id: u32) -> Self {
        Self {
            base: IsndSound::new(sound_id),
            is3d_init: false,
            buffer_3d_id: None,
        }
    }

    /// Mirrors `ISND_3Dsound::Close` (`IS_3Dsound.cpp:104-113`).
    pub fn close(&mut self, state: &mut SoundChannelState) {
        self.is3d_init = false;
        if let Some(buf3d) = self.buffer_3d_id.take() {
            state.released_3d_buffers.push(buf3d);
        }
        self.base.close(state);
    }

    /// `ISND_3Dsound::`scalar deleting destructor'` (LS3DF.dll `0x1007b390`).
    ///
    /// Calls `~ISND_3Dsound()` -> `ISND_3Dsound::Close()`, chains to base
    /// `ISND_sound::~ISND_sound()`, and honors the scalar heap-free flag.
    pub fn scalar_deleting_destructor(
        &mut self,
        state: &mut SoundChannelState,
        flags: u32,
    ) -> DeleteReport {
        self.close(state);
        self.base.destroyed = true;
        DeleteReport {
            destroyed_count: 1,
            freed_heap: (flags & DELETE_FLAG_FREE_HEAP) != 0,
            vector_delete: false,
        }
    }
}

/// PCM wave format descriptor built inside `ISND_driver::InitEAX`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WaveFormatEx {
    pub format_tag: u16,
    pub channels: u16,
    pub samples_per_sec: u32,
    pub avg_bytes_per_sec: u32,
    pub block_align: u16,
    pub bits_per_sample: u16,
    pub cb_size: u16,
}

/// DirectSound buffer descriptor built inside `ISND_driver::InitEAX`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DsBufferDesc {
    pub dw_flags: u32,
    pub dw_buffer_bytes: u32,
    pub format: WaveFormatEx,
}

/// Abstract DirectSound8 / EAX property-set interface used by `IsndDriver::init_eax`.
pub trait DirectSoundEaxBackend {
    fn create_sound_buffer(&mut self, desc: &DsBufferDesc) -> Option<u32>;
    fn query_buffer8(&mut self, buffer_id: u32) -> Option<u32>;
    fn query_3d_buffer(&mut self, buffer8_id: u32) -> Option<u32>;
    fn query_ks_property_set(&mut self, buffer_3d_id: u32) -> Option<u32>;
    fn release_buffer(&mut self, buffer_id: u32);
    fn release_buffer8(&mut self, buffer8_id: u32);
    fn release_3d_buffer(&mut self, buffer_3d_id: u32);
    fn query_support(&mut self, prop_set_id: u32, guid: Guid, prop_id: u32) -> Option<u32>;
    fn set_i32_property(&mut self, prop_set_id: u32, guid: Guid, prop_id: u32, value: i32) -> bool;
}

/// DirectSound driver state (`ISND_driver`, `ISound.h` / `IS_driver.cpp`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct IsndDriver {
    pub has_ds8: bool,
    pub eax_property_set: Option<u32>,
    pub ds_property: Option<u32>,
    pub create_flags: u32,
    pub log_lines: Vec<String>,
}

impl IsndDriver {
    pub fn new(has_ds8: bool, create_flags: u32) -> Self {
        Self {
            has_ds8,
            eax_property_set: None,
            ds_property: None,
            create_flags,
            log_lines: Vec::new(),
        }
    }

    /// `ISND_driver::InitEAX` (LS3DF.dll `0x1007bc10`, `IS_driver.cpp:218-277`).
    ///
    /// Probes hardware 3D buffer creation, obtains an `IKsPropertySet`, marks
    /// `ISNDINIT_EAX`, and unless `ISNDINIT_NOEAX` is set verifies full GET+SET
    /// support for both EAX 3.0 listener and buffer properties before enabling
    /// `ISNDINIT_EAX30` and initializing `DSPROPERTY_EAXLISTENER_ROOM` to
    /// `EAXLISTENER_MINROOM` (-10000).
    ///
    /// Returns `1` on success and `0` on failure, matching the original `int`.
    pub fn init_eax(&mut self, backend: &mut dyn DirectSoundEaxBackend) -> i32 {
        if !self.has_ds8 {
            return 0;
        }

        if self.eax_property_set.is_none() {
            if self.ds_property.is_none() {
                let channels: u16 = 1;
                let samples_per_sec: u32 = 22050;
                let bits_per_sample: u16 = 16;
                let block_align = (bits_per_sample / 8) * channels;
                let avg_bytes_per_sec = u32::from(block_align) * samples_per_sec;
                let format = WaveFormatEx {
                    format_tag: WAVE_FORMAT_PCM,
                    channels,
                    samples_per_sec,
                    avg_bytes_per_sec,
                    block_align,
                    bits_per_sample,
                    cb_size: 0,
                };
                let desc = DsBufferDesc {
                    dw_flags: DSBCAPS_STATIC | DSBCAPS_LOC_HARDWARE | DSBCAPS_CTRL_3D,
                    dw_buffer_bytes: 64,
                    format,
                };
                let Some(buffer) = backend.create_sound_buffer(&desc) else {
                    return 0;
                };
                let Some(buffer8) = backend.query_buffer8(buffer) else {
                    backend.release_buffer(buffer);
                    return 0;
                };
                let Some(buf3d) = backend.query_3d_buffer(buffer8) else {
                    backend.release_buffer(buffer);
                    backend.release_buffer8(buffer8);
                    return 0;
                };
                self.ds_property = Some(buf3d);
                backend.release_buffer(buffer);
                backend.release_buffer8(buffer8);
            }

            let Some(prop_buf3d) = self.ds_property else {
                return 0;
            };
            let Some(prop_set) = backend.query_ks_property_set(prop_buf3d) else {
                backend.release_3d_buffer(prop_buf3d);
                self.ds_property = None;
                return 0;
            };
            self.eax_property_set = Some(prop_set);
        }

        self.create_flags |= ISNDINIT_EAX;

        if (self.create_flags & ISNDINIT_NOEAX) == 0 {
            if let Some(prop_set) = self.eax_property_set {
                let needed = KSPROPERTY_SUPPORT_GET | KSPROPERTY_SUPPORT_SET;
                let listener_ok = backend
                    .query_support(
                        prop_set,
                        DSPROPSETID_EAX30_LISTENER_PROPERTIES,
                        DSPROPERTY_EAXLISTENER_ALLPARAMETERS,
                    )
                    .map(|mask| (mask & needed) == needed)
                    .unwrap_or(false);
                let buffer_ok = listener_ok
                    && backend
                        .query_support(
                            prop_set,
                            DSPROPSETID_EAX30_BUFFER_PROPERTIES,
                            DSPROPERTY_EAXBUFFER_ALLPARAMETERS,
                        )
                        .map(|mask| (mask & needed) == needed)
                        .unwrap_or(false);
                if buffer_ok {
                    self.create_flags |= ISNDINIT_EAX30;
                    self.log_lines
                        .push(String::from("*** FULL EAX 3.0 available ***"));
                    let _ = backend.set_i32_property(
                        prop_set,
                        DSPROPSETID_EAX30_LISTENER_PROPERTIES,
                        DSPROPERTY_EAXLISTENER_ROOM,
                        EAXLISTENER_MINROOM,
                    );
                }
            }
        }

        1
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Debug, Default)]
    struct MockEaxBackend {
        fail_create_buffer: bool,
        fail_query_buffer8: bool,
        fail_query_3d_buffer: bool,
        fail_query_ks: bool,
        listener_support: Option<u32>,
        buffer_support: Option<u32>,
        last_desc: Option<DsBufferDesc>,
        released_buffers: Vec<u32>,
        released_buffer8s: Vec<u32>,
        released_3d_buffers: Vec<u32>,
        set_calls: Vec<(u32, Guid, u32, i32)>,
    }

    impl DirectSoundEaxBackend for MockEaxBackend {
        fn create_sound_buffer(&mut self, desc: &DsBufferDesc) -> Option<u32> {
            self.last_desc = Some(*desc);
            if self.fail_create_buffer {
                None
            } else {
                Some(101)
            }
        }

        fn query_buffer8(&mut self, _buffer_id: u32) -> Option<u32> {
            if self.fail_query_buffer8 {
                None
            } else {
                Some(202)
            }
        }

        fn query_3d_buffer(&mut self, _buffer8_id: u32) -> Option<u32> {
            if self.fail_query_3d_buffer {
                None
            } else {
                Some(303)
            }
        }

        fn query_ks_property_set(&mut self, _buffer_3d_id: u32) -> Option<u32> {
            if self.fail_query_ks {
                None
            } else {
                Some(404)
            }
        }

        fn release_buffer(&mut self, buffer_id: u32) {
            self.released_buffers.push(buffer_id);
        }

        fn release_buffer8(&mut self, buffer8_id: u32) {
            self.released_buffer8s.push(buffer8_id);
        }

        fn release_3d_buffer(&mut self, buffer_3d_id: u32) {
            self.released_3d_buffers.push(buffer_3d_id);
        }

        fn query_support(&mut self, _prop_set_id: u32, guid: Guid, prop_id: u32) -> Option<u32> {
            if guid == DSPROPSETID_EAX30_LISTENER_PROPERTIES
                && prop_id == DSPROPERTY_EAXLISTENER_ALLPARAMETERS
            {
                self.listener_support
            } else if guid == DSPROPSETID_EAX30_BUFFER_PROPERTIES
                && prop_id == DSPROPERTY_EAXBUFFER_ALLPARAMETERS
            {
                self.buffer_support
            } else {
                None
            }
        }

        fn set_i32_property(
            &mut self,
            prop_set_id: u32,
            guid: Guid,
            prop_id: u32,
            value: i32,
        ) -> bool {
            self.set_calls.push((prop_set_id, guid, prop_id, value));
            true
        }
    }

    #[test]
    fn vbuffer_ptr_list_push_back_grows_by_32() {
        let mut list = VBufferPtrList::new();
        assert!(list.is_empty());
        assert_eq!(list.reserved(), 0);
        for i in 1..=33u32 {
            assert!(list.push_back(i * 10));
        }
        assert_eq!(list.size(), 33);
        assert_eq!(list.reserved(), 64);
        assert_eq!(list.get(0), Some(10));
        assert_eq!(list.get(32), Some(330));
        assert_eq!(list.get(33), None);
    }

    #[test]
    fn sort_list_reallocate_preserves_and_sorts_entries() {
        let mut list = SortListI32::new();
        assert!(!list.reallocate(0));
        assert!(!list.reallocate(MAX_SORT_LIST_CAPACITY + 1));

        assert!(list.add(10, 500));
        assert!(list.add(20, 100));
        assert!(list.add(30, 300));
        assert_eq!(list.count(), 3);
        assert_eq!(list.reserved(), 4);

        // Reject shrinking below active count without losing data.
        assert!(!list.reallocate(2));
        assert_eq!(list.count(), 3);
        assert_eq!(list.reserved(), 4);

        assert!(list.reallocate(8));
        assert_eq!(list.reserved(), 8);
        assert_eq!(list.count(), 3);

        list.sort(0);
        assert_eq!(list.get_data(0), Some(20));
        assert_eq!(list.get_data(1), Some(30));
        assert_eq!(list.get_data(2), Some(10));
        assert_eq!(list.get_data(3), None);
    }

    #[test]
    fn we_list_reserve_and_push_back() {
        let mut list = WeList::new();
        assert!(list.reserve(4));
        assert_eq!(list.reserved(), 4);
        assert!(list.reserve(2)); // does not shrink
        assert_eq!(list.reserved(), 4);
        assert!(!list.reserve(MAX_LIST_CAPACITY + 1));

        let item = WeStruct {
            corners: Vec3Quad {
                corners: [
                    Vec3::new(-1.0, 0.0, 0.0),
                    Vec3::new(1.0, 0.0, 0.0),
                    Vec3::new(1.0, 1.0, 0.0),
                    Vec3::new(-1.0, 1.0, 0.0),
                ],
            },
            pos: Vec3::new(3.0, 4.0, 5.0),
            min_y: -2.0,
            angle: 0.5,
            phase: 42,
        };
        for _ in 0..5 {
            assert!(list.push_back(&item));
        }
        assert_eq!(list.size(), 5);
        assert_eq!(list.reserved(), 5);
        assert_eq!(list.get(4), Some(&item));
    }

    #[test]
    fn dummy_list_push_back_preserves_geometry() {
        let mut list = DummyList::new();
        let d = DummyStruct {
            dummy_id: 77,
            update_count: 9,
            planes: PlaneTriplet {
                planes: [
                    Plane {
                        normal: Vec3::new(1.0, 0.0, 0.0),
                        d: -2.0,
                    },
                    Plane {
                        normal: Vec3::new(0.0, 1.0, 0.0),
                        d: -3.0,
                    },
                    Plane {
                        normal: Vec3::new(0.0, 0.0, 1.0),
                        d: -4.0,
                    },
                ],
            },
            center: Vec3::new(10.0, 20.0, 30.0),
            radius_2: 144.0,
            size: Vec3Extents {
                dims: [2.0, 4.0, 6.0],
            },
        };
        assert!(list.push_back(&d));
        assert_eq!(list.size(), 1);
        assert_eq!(list.get(0), Some(&d));
    }

    #[test]
    fn vertex_struct_and_list_defaults() {
        let v = VertexStruct::new();
        assert_eq!(v.pos, Vec3::new(0.0, 0.0, 0.0));
        assert_eq!(v.uv, Vec2::new(0.0, 0.0));
        assert_eq!(v.lit_uv, Vec2::new(0.0, 0.0));
        assert!(!v.done);
        assert_eq!(v.index, 0);
        assert_eq!(v.normal, Vec3::new(0.0, 0.0, 0.0));

        let mut list = VertexStructList::new();
        assert_eq!(list.grow_size(), 2);
        assert!(list.is_empty());
        assert_eq!(list.reserved(), 0);
        assert!(list.push_back(&v));
        assert_eq!(list.reserved(), 2);
        assert_eq!(list.size(), 1);
    }

    #[test]
    fn sound_ptr_list_find_and_remove() {
        let mut list = SoundPtrList::new();
        assert!(!list.find(5));
        assert!(list.push_back(11));
        assert!(list.push_back(22));
        assert!(list.push_back(33));
        assert!(list.find(11));
        assert!(list.find(22));
        assert!(list.find(33));
        assert!(!list.find(44));
        assert!(list.remove(22));
        assert!(!list.find(22));
        assert!(list.find(33));
        assert_eq!(list.size(), 2);
    }

    #[test]
    fn offset_list_reserve_and_assign() {
        let mut src = OffsetList::new();
        assert_eq!(src.grow_size(), 10);
        assert!(src.reserve(16));
        assert_eq!(src.reserved(), 16);
        assert!(!src.reserve(MAX_LIST_CAPACITY + 1));

        assert!(src.push_back(&OffsetStruct {
            x: 4,
            y: 8,
            rotated: false,
        }));
        assert!(src.push_back(&OffsetStruct {
            x: 16,
            y: 32,
            rotated: true,
        }));

        let mut dst = OffsetList::new();
        assert!(dst.push_back(&OffsetStruct {
            x: 99,
            y: 99,
            rotated: true,
        }));
        assert!(dst.assign(&src));
        assert_eq!(dst.size(), 2);
        assert_eq!(dst.reserved(), 2);
        assert_eq!(
            dst.get(1),
            Some(&OffsetStruct {
                x: 16,
                y: 32,
                rotated: true,
            })
        );
    }

    #[test]
    fn texbl_assign_push_back_and_deleting_destructors() {
        let mut block = TexBlStruct::new();
        block.sx = 256;
        block.sy = 256;
        block.free_area = 65536;
        block.lost_area = 12;
        block.first_rect_id = Some(1);
        block.last_rect_id = Some(2);
        block.texture_id = Some(99);
        assert!(block.offsets.push_back(&OffsetStruct {
            x: 0,
            y: 0,
            rotated: false,
        }));
        assert!(block.offsets.push_back(&OffsetStruct {
            x: 32,
            y: 0,
            rotated: true,
        }));

        let mut assigned = TexBlStruct::new();
        assert!(assigned.assign(&block));
        assert_eq!(assigned, block);

        let mut list = TexBlList::new();
        assert!(list.push_back(&block));
        assert!(list.push_back(&block));
        assert!(list.push_back(&block));
        assert_eq!(list.reserved(), 3);
        // Trigger growth via default push_back.
        {
            let added = list.push_back_default().expect("push_back_default");
            added.sx = 512;
            added.sy = 512;
            assert!(added.offsets.push_back(&OffsetStruct {
                x: 64,
                y: 64,
                rotated: false,
            }));
        }
        assert_eq!(list.size(), 4);
        assert_eq!(list.reserved(), 6);
        assert_eq!(list.get(3).map(|b| b.sx), Some(512));

        let destroy_report = list.destroy();
        assert_eq!(destroy_report.blocks_destroyed, 6);
        assert_eq!(destroy_report.offsets_cleared, 7);
        assert!(list.is_empty());
        assert_eq!(list.reserved(), 0);

        // Direct scalar vs vector deleting destructor checks.
        let mut vec_blocks = vec![block.clone(), block.clone()];
        let scalar_keep = TexBlStruct::vector_deleting_destructor(&mut vec_blocks, 0);
        assert_eq!(scalar_keep.destroyed_count, 1);
        assert!(!scalar_keep.freed_heap);
        assert!(!scalar_keep.vector_delete);
        assert!(vec_blocks[0].offsets.is_empty());
        assert_eq!(vec_blocks[1].offsets.size(), 2);

        let vec_free = TexBlStruct::vector_deleting_destructor(
            &mut vec_blocks,
            DELETE_FLAG_VECTOR | DELETE_FLAG_FREE_HEAP,
        );
        assert_eq!(vec_free.destroyed_count, 2);
        assert!(vec_free.freed_heap);
        assert!(vec_free.vector_delete);
        assert!(vec_blocks.is_empty());
    }

    #[test]
    fn render_list_destructors_free_all_storage() {
        let mut add_fg = AddFgHelpStruct::new();
        assert!(add_fg.fgroups.push_back(&RenderFgHelpStruct {
            vis_id: 1,
            sort_value: 7,
            ..RenderFgHelpStruct::default()
        }));
        assert!(add_fg.sort.add(0, 7));
        add_fg.num_opaque = 1;
        add_fg.destroy();
        assert!(add_fg.fgroups.is_empty());
        assert_eq!(add_fg.fgroups.reserved(), 0);
        assert!(add_fg.sort.is_empty());
        assert_eq!(add_fg.sort.reserved(), 0);
        assert_eq!(add_fg.num_opaque, 0);

        let mut part_hlp = ParticleHelpStruct::new();
        assert!(part_hlp.visuals.push_back(&ParticleItem {
            vis_id: 5,
            sort_value: 0x0001_0004,
        }));
        assert!(part_hlp.sort.add(0, 0x0001_0004));
        part_hlp.destroy();
        assert!(part_hlp.visuals.is_empty());
        assert_eq!(part_hlp.visuals.reserved(), 0);
        assert!(part_hlp.sort.is_empty());
        assert_eq!(part_hlp.sort.reserved(), 0);
    }

    #[test]
    fn part_base_and_element_destructors() {
        let mut base = I3dPartBase {
            id: 10,
            sector_id: Some(3),
            mesh_id: Some(8),
            ..I3dPartBase::default()
        };
        let rep = base.scalar_deleting_destructor(DELETE_FLAG_FREE_HEAP);
        assert!(base.destroyed);
        assert_eq!(base.sector_id, None);
        assert_eq!(base.mesh_id, None);
        assert!(rep.freed_heap);

        let mut emitor = EmitorElements::new();
        assert!(emitor.add(55));
        assert!(emitor.add(66));
        let mut elem = I3dPartElement {
            base: I3dPartBase {
                id: 55,
                sector_id: Some(1),
                mesh_id: Some(2),
                ..I3dPartBase::default()
            },
            emitor_id: Some(9),
            life: 1000,
            life_max: 1500,
            age: 500,
            speed: 2.0,
        };
        let rep_elem = elem.scalar_deleting_destructor(Some(&mut emitor), 0);
        assert!(!rep_elem.freed_heap);
        assert!(elem.base.destroyed);
        assert_eq!(elem.emitor_id, None);
        assert!(!emitor.contains(55));
        assert!(emitor.contains(66));
    }

    #[test]
    fn projector_scene_sector_shadow_singlemesh_destructors() {
        let mut events = TeardownEvents::default();
        let mut proj = I3dProjector {
            texture_id: Some(11),
            material_id: Some(22),
            verts: vec![ShadowVertex::default(); 4],
            faces: vec![0, 1, 2, 0, 2, 3],
            rfg: vec![RenderFgHelpStruct::default(); 2],
            vb: BufferBlockHandle {
                buffer_id: 1,
                gpu_handle: 2,
                base: 0,
            },
            ib: BufferBlockHandle {
                buffer_id: 3,
                gpu_handle: 4,
                base: 0,
            },
            destroyed: false,
        };
        let pr = proj.scalar_deleting_destructor(&mut events, DELETE_FLAG_FREE_HEAP);
        assert!(pr.freed_heap);
        assert!(proj.destroyed);
        assert_eq!(events.released_textures, vec![11]);
        assert_eq!(events.released_materials, vec![22]);
        assert_eq!(events.freed_vbs, 1);
        assert_eq!(events.freed_ibs, 1);

        // I3D_scene destructor.
        let mut globals = SceneDriverGlobals {
            ws_ref_cnt: 1,
            snow_texture_id: Some(77),
            ws_vb: BufferBlockHandle {
                buffer_id: 9,
                gpu_handle: 10,
                base: 0,
            },
            scenes: CList::with_grow_size(PTR_LIST_DEFAULT_GROW),
            ..SceneDriverGlobals::default()
        };
        assert!(globals.scenes.push_back(&42));
        let mut scene = I3dScene::new(42);
        scene.current_camera_id = Some(100);
        scene.primary_sector_id = Some(1);
        scene.backdrop_sector_id = Some(2);
        scene.omni_sector_id = Some(3);
        scene.near_sector_id = Some(4);
        scene.listener = Some(Isnd3dListener::new());
        assert!(scene.owned_frames.push_back(&200));
        assert!(scene.lensflares.push_back(&300));
        let mut scene_events = TeardownEvents::default();
        let sr = scene.scalar_deleting_destructor(
            &mut globals,
            &mut scene_events,
            DELETE_FLAG_FREE_HEAP,
        );
        assert!(sr.freed_heap);
        assert!(scene.closed);
        assert!(scene.destroyed);
        assert_eq!(globals.ws_ref_cnt, 0);
        assert_eq!(globals.snow_texture_id, None);
        assert!(!globals.scenes.find(&42));
        assert_eq!(scene_events.released_sectors, vec![1, 2, 3, 4]);
        assert_eq!(scene_events.released_textures, vec![77]);
        assert_eq!(scene_events.freed_vbs, 1);

        // I3D_sector destructor.
        let mut sector = I3dSector::new(7);
        sector.scene_id = Some(42);
        sector.occluder_id = Some(88);
        assert!(sector.lights.push_back(&501));
        assert!(sector.sounds.push_back(601));
        assert!(sector.portals.push_back(&701));
        assert!(sector.portals_in.push_back(&702));
        sector.verts.push(Vec3::new(1.0, 2.0, 3.0));
        sector.faces.extend_from_slice(&[0, 1, 2]);
        let mut sctx = SectorTeardownContext {
            sector_version: 5,
            ..SectorTeardownContext::default()
        };
        let sec_rep = sector.scalar_deleting_destructor(&mut sctx, DELETE_FLAG_FREE_HEAP);
        assert!(sec_rep.freed_heap);
        assert!(sector.destroyed);
        assert_eq!(sctx.sector_version, 6);
        assert!(sctx.detached_from_scene_ring);
        assert_eq!(sctx.detached_occluder_id, Some(88));
        assert_eq!(sctx.unlinked_lights, vec![501]);
        assert_eq!(sctx.deleted_sounds, vec![601]);
        assert_eq!(sctx.deleted_portals, vec![701]);
        assert_eq!(sctx.disconnected_incoming_portals, vec![702]);

        // I3D_shadow & I3D_shadow_visual destructors.
        let mut shd_ctx = ShadowTeardownContext {
            global_shadow_list: CList::with_grow_size(PTR_LIST_DEFAULT_GROW),
            ..ShadowTeardownContext::default()
        };
        assert!(shd_ctx.global_shadow_list.push_back(&90));
        let mut shadow = I3dShadow {
            shadow_id: 90,
            def_id: Some(12),
            scene_id: Some(42),
            visual_id: Some(91),
            texture_id: Some(92),
            frames: vec![ShadowBoundFrame {
                frame_id: 333,
                frm_flags: FRMFLAGS_SHADOW | 0x1,
                num_verts: 8,
            }],
            verts: vec![Vec3::default(); 8],
            points: vec![0.0; 16],
            faces: vec![0, 1, 2],
            shd_flags: 0x3f,
            verts_count: 5,
            lights_count: 6,
            destroyed: false,
        };
        let shd_rep = shadow.scalar_deleting_destructor(&mut shd_ctx, DELETE_FLAG_FREE_HEAP);
        assert!(shd_rep.freed_heap);
        assert!(shadow.destroyed);
        assert_eq!(shadow.verts_count, -1);
        assert_eq!(shadow.lights_count, -1);
        assert!(!shd_ctx.global_shadow_list.find(&90));
        assert_eq!(shd_ctx.removed_from_scene, Some(42));
        assert_eq!(shd_ctx.released_def_id, Some(12));
        assert_eq!(shd_ctx.released_texture_id, Some(92));
        assert_eq!(shd_ctx.released_visual_id, Some(91));
        assert_eq!(shd_ctx.cleared_frame_ids, vec![333]);

        let mut sv = I3dShadowVisual {
            shadow_id: Some(90),
            verts: vec![ShadowVertex::default(); 3],
            faces: vec![0, 1, 2],
            vb: BufferBlockHandle {
                buffer_id: 5,
                gpu_handle: 6,
                base: 0,
            },
            ib: BufferBlockHandle {
                buffer_id: 7,
                gpu_handle: 8,
                base: 0,
            },
            destroyed: false,
        };
        let mut sv_events = TeardownEvents::default();
        let sv_rep = sv.scalar_deleting_destructor(&mut sv_events, DELETE_FLAG_FREE_HEAP);
        assert!(sv_rep.freed_heap);
        assert!(sv.destroyed);
        assert_eq!(sv_events.freed_vbs, 1);
        assert_eq!(sv_events.freed_ibs, 1);

        // I3D_singlemesh destructor.
        let mut sm = I3dSinglemesh::new(500);
        sm.joints.push(SinglemeshJointRef {
            joint_id: 1,
            attached_singlemesh: Some(500),
        });
        sm.joints.push(SinglemeshJointRef {
            joint_id: 2,
            attached_singlemesh: Some(500),
        });
        sm.lods[0] = Some(SinglemeshLod {
            def_id: Some(777),
            vb_skin: BufferBlockHandle {
                buffer_id: 11,
                gpu_handle: 12,
                base: 0,
            },
            joints_changed: 3,
        });
        let mut sm_ctx = SinglemeshTeardownContext::default();
        let sm_rep = sm.scalar_deleting_destructor(&mut sm_ctx, DELETE_FLAG_FREE_HEAP);
        assert!(sm_rep.freed_heap);
        assert!(sm.destroyed);
        assert_eq!(sm_ctx.detached_joints, vec![1, 2]);
        assert_eq!(sm_ctx.released_defs, vec![777]);
        assert_eq!(sm_ctx.freed_skin_vbs, 1);
        assert_eq!(sm_ctx.destroyed_lods, 1);
        assert!(sm.lods.iter().all(|slot| slot.is_none()));
    }

    #[test]
    fn brebre_constructor_and_shutdown_order() {
        let mut boot = BreBre::new(3_579_545);
        assert!(boot.log_cleared);
        assert_eq!(
            boot.log_lines[0],
            "LS3D Engine V3.95.1\t\t\tJun 24 2003    GetVer:395\n"
        );
        assert_eq!(boot.timer_frequency, 57);
        assert!(boot.global_igraph_alive);
        assert!(boot.i3d_driver_alive);
        assert!(boot.isnd_driver_alive);

        boot.shutdown();
        assert_eq!(
            boot.shutdown_order,
            vec!["pI3DDriver", "pGlobalIGraph", "pISndDriver"]
        );

        // Small frequency clamps to 1.
        let slow = BreBre::new(10_000);
        assert_eq!(slow.timer_frequency, 1);
    }

    #[test]
    fn isound_destructors_and_init_eax_paths() {
        let mut listener = Isnd3dListener::new();
        assert_eq!(listener.ref_count, 1);
        listener.destroy();
        assert!(listener.destroyed);

        let mut ch_state = SoundChannelState::new(30, ISNDINIT_EAX);
        assert!(ch_state.active_channel_sounds.push_back(&1));
        assert!(ch_state.terminated_channel_sounds.push_back(&1));
        let mut snd = IsndSound::new(1);
        snd.buffer_id = Some(10);
        snd.source_id = Some(20);
        let srep = snd.scalar_deleting_destructor(&mut ch_state, DELETE_FLAG_FREE_HEAP);
        assert!(srep.freed_heap);
        assert!(snd.destroyed);
        assert!(!ch_state.active_channel_sounds.find(&1));
        assert!(!ch_state.terminated_channel_sounds.find(&1));
        assert_eq!(ch_state.stopped_buffers, vec![10]);
        assert_eq!(ch_state.released_buffers, vec![10]);
        assert_eq!(ch_state.released_sources, vec![20]);

        let mut ch3d = SoundChannelState::new(30, ISNDINIT_EAX);
        let mut snd3d = Isnd3dSound::new(2);
        snd3d.is3d_init = true;
        snd3d.buffer_3d_id = Some(30);
        snd3d.base.buffer_id = Some(31);
        snd3d.base.source_id = Some(32);
        let rep3d = snd3d.scalar_deleting_destructor(&mut ch3d, DELETE_FLAG_FREE_HEAP);
        assert!(rep3d.freed_heap);
        assert!(!snd3d.is3d_init);
        assert!(snd3d.base.destroyed);
        assert_eq!(ch3d.released_3d_buffers, vec![30]);
        assert_eq!(ch3d.released_buffers, vec![31]);
        assert_eq!(ch3d.released_sources, vec![32]);

        // ISND_driver::InitEAX full success path.
        let mut driver = IsndDriver::new(true, 0);
        let mut backend = MockEaxBackend {
            listener_support: Some(KSPROPERTY_SUPPORT_GET | KSPROPERTY_SUPPORT_SET),
            buffer_support: Some(KSPROPERTY_SUPPORT_GET | KSPROPERTY_SUPPORT_SET),
            ..MockEaxBackend::default()
        };
        assert_eq!(driver.init_eax(&mut backend), 1);
        assert_eq!(driver.create_flags, ISNDINIT_EAX | ISNDINIT_EAX30);
        assert_eq!(driver.ds_property, Some(303));
        assert_eq!(driver.eax_property_set, Some(404));
        assert_eq!(backend.released_buffers, vec![101]);
        assert_eq!(backend.released_buffer8s, vec![202]);
        assert_eq!(driver.log_lines, vec!["*** FULL EAX 3.0 available ***"]);
        assert_eq!(
            backend.set_calls,
            vec![(
                404,
                DSPROPSETID_EAX30_LISTENER_PROPERTIES,
                DSPROPERTY_EAXLISTENER_ROOM,
                EAXLISTENER_MINROOM
            )]
        );
        let desc = backend.last_desc.expect("buffer desc");
        assert_eq!(desc.dw_buffer_bytes, 64);
        assert_eq!(desc.format.samples_per_sec, 22050);
        assert_eq!(desc.format.block_align, 2);
        assert_eq!(desc.format.avg_bytes_per_sec, 44100);

        // Failure when no DirectSound8 device.
        let mut no_ds = IsndDriver::new(false, 0);
        let mut b2 = MockEaxBackend::default();
        assert_eq!(no_ds.init_eax(&mut b2), 0);

        // Failure when IKsPropertySet query fails releases ds_property.
        let mut fail_ks = IsndDriver::new(true, 0);
        let mut b3 = MockEaxBackend {
            fail_query_ks: true,
            ..MockEaxBackend::default()
        };
        assert_eq!(fail_ks.init_eax(&mut b3), 0);
        assert_eq!(fail_ks.ds_property, None);
        assert_eq!(b3.released_3d_buffers, vec![303]);

        // NOEAX flag sets ISNDINIT_EAX but skips EAX 3.0 probe.
        let mut no_eax = IsndDriver::new(true, ISNDINIT_NOEAX);
        let mut b4 = MockEaxBackend {
            listener_support: Some(KSPROPERTY_SUPPORT_GET | KSPROPERTY_SUPPORT_SET),
            buffer_support: Some(KSPROPERTY_SUPPORT_GET | KSPROPERTY_SUPPORT_SET),
            ..MockEaxBackend::default()
        };
        assert_eq!(no_eax.init_eax(&mut b4), 1);
        assert_eq!(no_eax.create_flags, ISNDINIT_NOEAX | ISNDINIT_EAX);
        assert!(b4.set_calls.is_empty());
    }

    #[test]
    fn m18_round1_shadow_flag_and_sort_list_reserve_regressions() {
        // #9: FRMFLAGS_SHADOW must be 0x8000 (not 0x2000).
        assert_eq!(FRMFLAGS_SHADOW, 0x8000);
        let mut shd = I3dShadow {
            shadow_id: 1,
            frames: vec![ShadowBoundFrame {
                frame_id: 7,
                frm_flags: FRMFLAGS_SHADOW | 0x2000 | 0x1,
                num_verts: 4,
            }],
            ..I3dShadow::default()
        };
        let mut cleared_flags = shd.frames[0].frm_flags;
        cleared_flags &= !FRMFLAGS_SHADOW;
        assert_eq!(cleared_flags, 0x2001);
        let mut ctx = ShadowTeardownContext::default();
        shd.close(&mut ctx);
        assert_eq!(ctx.cleared_frame_ids, vec![7]);

        // #10: SortListI32::reserve resets count to 0 when replacing base storage.
        let mut list = SortListI32::new();
        assert!(list.add(10, 1));
        assert!(list.add(20, 2));
        assert_eq!(list.count(), 2);
        assert_eq!(list.reserved(), 2);
        // No-op reserve does not discard existing contents.
        assert!(list.reserve(2));
        assert_eq!(list.count(), 2);
        assert_eq!(list.get_data(0), Some(10));
        // Over-cap reserve fails without mutating count or entries.
        assert!(!list.reserve(MAX_SORT_LIST_CAPACITY + 1));
        assert_eq!(list.count(), 2);
        // Growing reserve replaces storage and resets count to 0.
        assert!(list.reserve(8));
        assert_eq!(list.reserved(), 8);
        assert_eq!(list.count(), 0);
        assert_eq!(list.get_data(0), None);
    }
}
