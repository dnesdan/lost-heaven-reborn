//! PC ITexture lifetime and concrete material integration.
//! Original PC LS3DF.dll SHA-256:
//! e211c85009440d6c032f2074d79184f074a9a046574648745c2594b4cef178a6.
//! Scoped RVAs: ctor0x75c10, Release0x75cd0, nondeleting dtor0x75c50,
//! Close0x78680, Unlock0x78820; managed removal0x7aee0 is defined in texture_manager. ITexture/C_str names have original PS2
//! provenance; PC layout/order are independently evidenced, not PS2 equivalence.
//! TextureResources owns canonical texture identity. The factory module adds a
//! bounded immediate filename/Create CPU adapter; GPU upload and Lock remain
//! external. Constructor-unwritten fields remain unavailable.
//! Managed ownership requires an admitted seeded world and real optional backend
//! capability; unknown managed/queued/pool state rejects before effects.
//! Required surface/graphics/pixels/string/buffer effects are external, serialized
//! and nonreentrant in one compatible live identity domain. Explicit cleanup is
//! necessary; Drop cannot run these callbacks. Host tombstones do not represent
//! native ITexture allocation/delete. Read-only getters include interrupted state.
use crate::buffer_managers::{self as bm, BufferBackend, VertexRequest};
use crate::i3d_object::{
    ObjectError, ObjectOperationError, ObjectResourceKey, ObjectResources, PlainLodKey,
};
use crate::managed_visual_resources::ManagedVisualBackend;
use crate::texture_manager::{
    CreationFormats, ManagedOperationError, ManagedTextureEffects, ManagedWorldIntake,
    ManagerError, RegistryIntake, TextureManager,
};
use crate::visual_resources::{
    self as vr, FaceGroupKey, MaterialKey, MeshLevelKey, MeshObjectKey, RawVertexBytesKey,
};
use lhr_math_native::c_str::{
    CStrBackend, CStrKey, CStrings, RepView, StringError, StringOperationError,
};
#[path = "texture_factory.rs"]
mod factory;
pub use factory::*;
#[path = "texture_load_image.rs"]
pub mod texture_load_image;
#[path = "texture_surface.rs"]
pub mod texture_surface;
use self::texture_surface::{
    Rect, TextureDrawSink, TextureSurfaceSink, TlVertex, LOCK_FLAG_NO_DIRTY_UPDATE, PRELOAD_POINT,
    PRIM_TRIANGLESTRIP, SAMPLER_CLAMP, SAMPLER_U, SAMPLER_V, SAMPLER_WRAP, TL_FVF,
    VERTEX_FORMAT_TLVERTEX,
};
use std::sync::atomic::{AtomicU64, Ordering};
static NEXT_TOKEN: AtomicU64 = AtomicU64::new(1);
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct TextureKey {
    arena: u64,
    slot: u32,
}
impl TextureKey {
    pub fn arena(self) -> u64 {
        self.arena
    }
    pub fn slot(self) -> u32 {
        self.slot
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct TextureGraphics(pub u64);
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct TextureSurface(pub u64);
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct PixelAllocation(pub u64);
/// Stable allocation identity of a managed record, distinct from active membership.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ManagedRecordKey(pub u64);
pub trait TextureBackend:
    BufferBackend + CStrBackend<Error = <Self as BufferBackend>::Error>
{
    /// Optional capability lookup is pure and stable throughout each call.
    /// None explicitly rejects managed cleanup before effects; it is not a
    /// successful replacement. Real implementations supply every required effect.
    fn managed_texture_effects(
        &mut self,
    ) -> Option<&mut dyn ManagedTextureEffects<Error = <Self as BufferBackend>::Error>> {
        None
    }
    /// Infallible native diagnostic side effect (`dbgPrintf`). Required, not
    /// defaulted: silently dropping the Reload/SaveToTGA log lines would
    /// diverge from the evidenced stub and error blocks.
    fn log_diagnostic(&mut self, message: TextureDiagnostic);
    fn duplicate_effects(
        &mut self,
    ) -> Option<&mut dyn TextureDuplicateEffects<Error = <Self as BufferBackend>::Error>> {
        None
    }
    fn tga_effects(
        &mut self,
    ) -> Option<&mut dyn TextureTgaEffects<Error = <Self as BufferBackend>::Error>> {
        None
    }
    fn presaved_effects(
        &mut self,
    ) -> Option<&mut dyn TexturePresavedEffects<Error = <Self as BufferBackend>::Error>> {
        None
    }
    fn unlock_surface(
        &mut self,
        surface: TextureSurface,
    ) -> Result<(), <Self as BufferBackend>::Error>;
    fn release_surface(
        &mut self,
        surface: TextureSurface,
    ) -> Result<(), <Self as BufferBackend>::Error>;
    fn release_texture_graphics(
        &mut self,
        texture: TextureGraphics,
    ) -> Result<(), <Self as BufferBackend>::Error>;
    fn delete_pixels(
        &mut self,
        pixels: PixelAllocation,
    ) -> Result<(), <Self as BufferBackend>::Error>;
    fn free_raw_vertices(
        &mut self,
        level: MeshLevelKey,
        bytes: RawVertexBytesKey,
    ) -> Result<(), <Self as BufferBackend>::Error>;
    fn creation_sink(
        &mut self,
    ) -> Option<&mut dyn texture_surface::TextureCreationSink<Error = <Self as BufferBackend>::Error>>
    {
        None
    }
}
/// LS3D_RESULT codes reached by the Duplicate/Reload/SaveToTGA ports
/// (mafia-re ls3df.h:21-35). PC LS3DF.dll SHA-256
/// e211c85009440d6c032f2074d79184f074a9a046574648745c2594b4cef178a6.
pub const I3D_OK: u32 = 0;
pub const I3DERR_OUTOFMEM: u32 = 0x80000002;
pub const I3DERR_UNSUPPORTED: u32 = 0x8000000e;
/// Evidenced D3D8 texture formats (SaveToTGA CMP immediates).
pub const D3DFMT_R8G8B8: u32 = 20;
pub const D3DFMT_A8R8G8B8: u32 = 21;
pub const D3DFMT_X8R8G8B8: u32 = 22;
pub const D3DFMT_R5G6B5: u32 = 23;
pub const D3DFMT_X1R5G5B5: u32 = 24;
pub const D3DFMT_A1R5G5B5: u32 = 25;
pub const D3DFMT_A4R4G4B4: u32 = 26;
pub const D3DFMT_L8: u32 = 50;
pub const D3DFMT_DXT1: u32 = 0x31545844;
pub const D3DFMT_DXT2: u32 = 0x32545844;
pub const D3DFMT_DXT3: u32 = 0x33545844;
pub const D3DFMT_DXT4: u32 = 0x34545844;
pub const D3DFMT_DXT5: u32 = 0x35545844;
/// Flag bit selecting the presaved `L` name suffix (mafia-re IGraph.h ITC_HALF).
pub const ITC_HALF: u32 = 0x2000;
/// Presaved DXT selectors (mafia-re ITexture.cpp:85-87).
pub const PRESAVED_DXT1: u8 = 1;
pub const PRESAVED_DXT1_ALPHA: u8 = 2;
pub const PRESAVED_DXT3: u8 = 3;
/// Presaved payload versions (static words at 0x1009d8d0/0x1009d8d2).
pub const PRESAVED_DXT_VERSION: u16 = 9;
pub const PRESAVED_TEX_VERSION: u16 = 1;
/// Native presaved name scratch size (`char file[256]`).
pub const PRESAVED_NAME_CAP: usize = 256;

/// Byte-exact native diagnostic lines. The `Compresed` typo is original
/// (LS3DF string at 0x100ab118).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TextureDiagnostic {
    ReloadNotImplemented,
    TgaCompressedPixelFormat(Vec<u8>),
    TgaCannotCreateFile(Vec<u8>),
    TgaCannotLockTexture,
}
/// Pure renderer for [`TextureDiagnostic`]; unit-tested byte-for-byte.
pub fn render_diagnostic(line: &TextureDiagnostic) -> Vec<u8> {
    match line {
        TextureDiagnostic::ReloadNotImplemented => {
            b"ITexture::Reload() - WAS NOT IMPLEMENTED !".to_vec()
        }
        TextureDiagnostic::TgaCompressedPixelFormat(name) => {
            let mut out = b"!! ITexture::SaveToTGA() - Cannot create file ".to_vec();
            out.extend_from_slice(name);
            out.extend_from_slice(b"  Compresed pixel format isn't supported");
            out
        }
        TextureDiagnostic::TgaCannotCreateFile(name) => {
            let mut out = b"!! ITexture::SaveToTGA() - Cannot create file ".to_vec();
            out.extend_from_slice(name);
            out
        }
        TextureDiagnostic::TgaCannotLockTexture => {
            b"!! ITexture::SaveToTGA() - Cannot lock texture".to_vec()
        }
    }
}
/// Opaque host handle for a `dtaOpenWrite` TGA stream. Byte buffers stay at
/// this platform/file boundary per the compatibility policy.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct TgaFile(pub u64);
/// Level-0 lock snapshot for SaveToTGA. The original reads live surface rows
/// while writing; no mutating callback runs between its Lock and per-row
/// writes, so capturing bytes plus pitch at lock time preserves order and
/// values.
pub enum TgaLevelLock {
    Locked {
        data: Vec<u8>,
        pitch: u32,
    },
    /// Native `Lock` null path: log `Cannot lock texture`, keep the file
    /// open, return false. The leaked handle is preserved, not repaired.
    Failed,
}
/// Opaque host handle for a `dtaOpen` presaved probe stream.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct PresavedFile(pub u64);
/// GPU/file effects for `Duplicate` (RVA 0x75d10). `None` capability rejects
/// before effects. `clone_pixels`/`duplicate_graphics` returning `None` are
/// clean native allocation failures (OUTOFMEM / host allocation); only `Err`
/// poisons.
pub trait TextureDuplicateEffects {
    type Error;
    fn clone_pixels(
        &mut self,
        src: PixelAllocation,
        bytes: u32,
    ) -> Result<Option<PixelAllocation>, Self::Error>;
    /// `CreateTexture` equivalent: managed pool (1), usage 0, then per-level
    /// copies via [`TextureDuplicateEffects::copy_graphics_levels`].
    fn duplicate_graphics(
        &mut self,
        src: TextureGraphics,
        width: u16,
        height: u16,
        levels: u16,
        format: u32,
    ) -> Result<Option<TextureGraphics>, Self::Error>;
    fn copy_graphics_levels(
        &mut self,
        src: TextureGraphics,
        dst: TextureGraphics,
        levels: u16,
    ) -> Result<(), Self::Error>;
    /// `Preload` equivalent (vtable +0x24): driver-upload draw, after the
    /// uncached-list push and `m_Init = true`.
    fn preload_texture(&mut self, graphics: TextureGraphics) -> Result<(), Self::Error>;
}
/// GPU/file effects for `SaveToTGA` (RVA 0x78e40). `open_tga_write` `None`
/// is the clean create-failure path; `TgaLevelLock::Failed` is the clean
/// lock-failure path with the file left open, as in the original.
pub trait TextureTgaEffects {
    type Error;
    fn open_tga_write(&mut self, name: &[u8]) -> Result<Option<TgaFile>, Self::Error>;
    fn write_tga(&mut self, file: TgaFile, bytes: &[u8]) -> Result<(), Self::Error>;
    fn close_tga(&mut self, file: TgaFile) -> Result<(), Self::Error>;
    fn lock_level_zero(&mut self, graphics: TextureGraphics) -> Result<TgaLevelLock, Self::Error>;
    fn unlock_level_zero(&mut self, graphics: TextureGraphics) -> Result<(), Self::Error>;
}
/// File/surface effects for the presaved probes (RVAs 0x78190/0x78430).
/// `open_presaved` `None` is `DTA_INVALID_HANDLE` (clean miss, no close).
/// Reads are exact-size: short data is a backend error, since the original
/// performs unchecked full `dtaRead`s. FILETIME payloads are read and
/// discarded -- the original never compares them (no `CompareFileTime` edge
/// in either body).
pub trait TexturePresavedEffects {
    type Error;
    fn open_presaved(&mut self, name: &[u8]) -> Result<Option<PresavedFile>, Self::Error>;
    fn read_presaved(&mut self, file: PresavedFile, out: &mut [u8]) -> Result<(), Self::Error>;
    fn close_presaved(&mut self, file: PresavedFile) -> Result<(), Self::Error>;
    /// `GetSurfaceLevel(i)->GetDesc().Size` per level; summed into `m_MemSize`
    /// with 32-bit wrapping, as in the original accumulation.
    fn presaved_level_size(
        &mut self,
        graphics: TextureGraphics,
        level: u16,
    ) -> Result<u32, Self::Error>;
    /// `LockRect`/`dtaRead`/`UnlockRect` triple as one ordered effect. The
    /// original checks no lock status here, so there is no failure path.
    fn write_presaved_level(
        &mut self,
        graphics: TextureGraphics,
        level: u16,
        bytes: &[u8],
    ) -> Result<(), Self::Error>;
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Observed<T> {
    Unavailable,
    Value(T),
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextureState {
    Live,
    Destructed,
}
#[derive(Debug, PartialEq, Eq)]
pub struct ITexture {
    pub uid: u16,
    pub graphics: Option<TextureGraphics>,
    pub lock_surface: Option<TextureSurface>,
    pub initialized: bool,
    pub references: u32,
    pub external_references: u32,
    pub material_references: u32,
    pub file_name: CStrKey,
    pub name: Observed<Option<RepView>>,
    pub alpha_file_name: CStrKey,
    pub alpha_name: Observed<Option<RepView>>,
    pub width: Observed<u16>,
    pub height: Observed<u16>,
    pub format: Observed<u32>,
    pub flags: u32,
    pub creation_flags: u32,
    pub color_key: Observed<u32>,
    pub pixels: Option<PixelAllocation>,
    /// Width is an upstream type projection; lifecycle code does not access it.
    /// Constructor leaves all four bytes at +0x40..43 unwritten; high padding
    /// is excluded, and Close preserves this selected low-word projection.
    pub levels: Observed<u16>,
    pub memory_size: u32,
    pub managed_record: Option<ManagedRecordKey>,
    pub state: TextureState,
    token: vr::TextureKey,
    intake_installed: bool,
    managed_admitted: bool,
    managed_prepared: bool,
    managed_created: bool,
}
#[derive(Clone, Copy, Debug)]
pub enum AlphaName<'a> {
    Null,
    Bytes(&'a [u8]),
    ShareFile,
}
/// Fresh ownership intake, not native Create or data upload. Each supplied COM
/// handle transfers one real owned reference; pixels transfer unique ownership.
pub struct TextureIntake<'a> {
    pub uid: u16,
    pub graphics: Option<TextureGraphics>,
    pub lock_surface: Option<TextureSurface>,
    pub pixels: Option<PixelAllocation>,
    pub initialized: bool,
    pub width: u16,
    pub height: u16,
    pub format: u32,
    pub flags: u32,
    pub creation_flags: u32,
    pub color_key: u32,
    pub levels: u16,
    pub memory_size: u32,
    pub file_name: Option<&'a [u8]>,
    pub name_offset: Option<u32>,
    pub alpha_file_name: AlphaName<'a>,
    pub alpha_name_offset: Option<u32>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CacheList {
    Cached,
    Uncached,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextureError {
    Poisoned,
    Object(ObjectError),
    String(StringError),
    ForeignArena,
    UnknownTexture(TextureKey),
    InvalidState,
    ManagedUnsupported,
    ReferenceOverflow,
    ReferenceOwned,
    InvalidIdentity,
    IntakeAlreadyInstalled,
    IntakeAllocationRejected,
    InvalidNameView,
    DuplicateCache,
    HostAllocation,
    IdentityOverflow,
    UnknownExternalString,
    Manager(ManagerError),
}
impl From<ManagerError> for TextureError {
    fn from(e: ManagerError) -> Self {
        Self::Manager(e)
    }
}
impl From<ObjectError> for TextureError {
    fn from(e: ObjectError) -> Self {
        Self::Object(e)
    }
}
impl From<StringError> for TextureError {
    fn from(e: StringError) -> Self {
        Self::String(e)
    }
}
#[derive(Debug, PartialEq, Eq)]
pub enum TextureOperationError<E> {
    State(TextureError),
    Backend(E),
    Manager(ManagedOperationError<E>),
}
impl<E> From<ManagerError> for TextureOperationError<E> {
    fn from(e: ManagerError) -> Self {
        Self::State(e.into())
    }
}
impl<E> From<TextureError> for TextureOperationError<E> {
    fn from(e: TextureError) -> Self {
        Self::State(e)
    }
}
impl<E> From<StringError> for TextureOperationError<E> {
    fn from(e: StringError) -> Self {
        Self::State(e.into())
    }
}
impl<E> From<ObjectError> for TextureOperationError<E> {
    fn from(e: ObjectError) -> Self {
        Self::State(e.into())
    }
}
fn string_result<T, E>(
    r: Result<T, StringOperationError<E>>,
) -> Result<T, TextureOperationError<E>> {
    r.map_err(|e| match e {
        StringOperationError::State(e) => e.into(),
        StringOperationError::Backend(e) => TextureOperationError::Backend(e),
    })
}
/// filename-builder error projection for the presaved probes. The builders
/// only fail on <4B source names with `Unsupported("presaved filename")`
/// (native `strlen - 4` underflow); the port refuses with `InvalidNameView`
/// instead of faulting. Any other factory error is unreachable from these
/// builders and maps the same way rather than forging a native word.
fn presaved_name_error<E>(error: TextureFactoryError) -> TextureOperationError<E> {
    match error {
        TextureFactoryError::Unsupported(_) => {
            TextureOperationError::State(TextureError::InvalidNameView)
        }
        TextureFactoryError::State(error) => TextureOperationError::State(error),
        _ => TextureOperationError::State(TextureError::InvalidNameView),
    }
}
struct Textures {
    identity: u64,
    slots: Vec<Option<ITexture>>,
    cached: Vec<TextureKey>,
    uncached: Vec<TextureKey>,
    poisoned: bool,
    manager: TextureManager,
}
impl Textures {
    fn texture(&self, k: TextureKey) -> Result<&ITexture, TextureError> {
        if k.arena != self.identity {
            return Err(TextureError::ForeignArena);
        }
        self.slots
            .get(k.slot.wrapping_sub(1) as usize)
            .and_then(Option::as_ref)
            .ok_or(TextureError::UnknownTexture(k))
    }
    fn texture_mut(&mut self, k: TextureKey) -> &mut ITexture {
        self.slots[(k.slot - 1) as usize].as_mut().unwrap()
    }
    fn live(&self, k: TextureKey) -> Result<&ITexture, TextureError> {
        let t = self.texture(k)?;
        if t.state != TextureState::Live {
            return Err(TextureError::InvalidState);
        }
        Ok(t)
    }
    fn token(&self, token: vr::TextureKey) -> Result<TextureKey, TextureError> {
        self.slots
            .iter()
            .position(|r| r.as_ref().is_some_and(|r| r.token == token))
            .map(|i| TextureKey {
                arena: self.identity,
                slot: i as u32 + 1,
            })
            .ok_or(TextureError::InvalidIdentity)
    }
    fn domain(&self, k: TextureKey) -> Result<(), TextureError> {
        let t = self.live(k)?;
        if t.managed_created && t.flags & 0x40 == 0 {
            if t.graphics.is_some() || t.flags & 0xc0000000 != 0 {
                return Err(TextureError::ManagedUnsupported);
            }
            return Ok(());
        }
        if t.managed_prepared && !t.managed_created {
            if t.graphics.is_none() && t.managed_record.is_none() && !self.manager.has_links(k) {
                return Ok(());
            }
            return Err(TextureError::ManagedUnsupported);
        }
        if t.managed_admitted {
            self.manager
                .validate_lifetime(k, t.flags, t.managed_record, t.graphics)?;
            Ok(())
        } else if t.flags & 0xc0000040 != 0
            || t.managed_record.is_some()
            || self.manager.has_links(k)
        {
            Err(TextureError::ManagedUnsupported)
        } else {
            Ok(())
        }
    }
    fn preflight_close<B: TextureBackend + ?Sized>(
        &self,
        k: TextureKey,
        b: &mut B,
    ) -> Result<(), TextureError> {
        self.domain(k)?;
        let t = self.texture(k)?;
        if t.managed_created && t.flags & 0x40 == 0 && self.manager.has_links(k) {
            return Err(TextureError::ManagedUnsupported);
        }
        if t.managed_admitted || (t.managed_prepared && t.flags & 0x40 != 0) {
            self.manager
                .validate_close(k, t.flags, t.managed_record, t.graphics)?;
            let effects = b
                .managed_texture_effects()
                .ok_or(TextureError::ManagedUnsupported)?;
            if self.manager.requires_creation_effects() && effects.creation_effects().is_none() {
                return Err(TextureError::ManagedUnsupported);
            }
        }
        Ok(())
    }
    fn remove_managed<B: TextureBackend + ?Sized>(
        &mut self,
        k: TextureKey,
        b: &mut B,
    ) -> Result<bool, TextureOperationError<<B as BufferBackend>::Error>> {
        self.domain(k)?;
        let effects = b
            .managed_texture_effects()
            .ok_or(TextureError::ManagedUnsupported)?;
        let flags = &mut self.slots[(k.slot - 1) as usize].as_mut().unwrap().flags;
        self.manager
            .remove(k, flags, effects)
            .map_err(TextureOperationError::Manager)
    }
    fn can_retain(&self, k: TextureKey) -> Result<(), TextureError> {
        if self.live(k)?.references >= i32::MAX as u32 {
            Err(TextureError::ReferenceOverflow)
        } else {
            Ok(())
        }
    }
    fn retain(&mut self, k: TextureKey, material: bool) -> Result<(), TextureError> {
        self.domain(k)?;
        self.can_retain(k)?;
        let t = self.texture_mut(k);
        t.references += 1;
        if material {
            t.material_references += 1;
        } else {
            t.external_references += 1;
        }
        Ok(())
    }
    fn call<T, E>(&mut self, r: Result<T, E>) -> Result<T, TextureOperationError<E>> {
        r.map_err(|e| {
            self.poisoned = true;
            TextureOperationError::Backend(e)
        })
    }
    /// Best-effort presaved-stream close before a backend failure propagates.
    /// Header-miss, levels-0, graphics-None and OOM paths all close first;
    /// backend-error paths (host-only: native reads are unchecked) do the
    /// same so no path leaks an open stream. A close failure is discarded —
    /// the original error wins. Poisoning stays with the caller (via the
    /// outer `call` or the method tail), exactly like the sibling ports.
    fn close_presaved_on_error<T, E>(
        &mut self,
        fx: &mut dyn TexturePresavedEffects<Error = E>,
        file: PresavedFile,
        op: Result<T, TextureOperationError<E>>,
    ) -> Result<T, TextureOperationError<E>> {
        match op {
            ok @ Ok(_) => ok,
            Err(error) => {
                let _ = self.call(fx.close_presaved(file));
                Err(error)
            }
        }
    }
    fn unlock<B: TextureBackend + ?Sized>(
        &mut self,
        k: TextureKey,
        b: &mut B,
    ) -> Result<(), TextureOperationError<<B as BufferBackend>::Error>> {
        if let Some(surface) = self.texture(k)?.lock_surface {
            self.call(b.unlock_surface(surface))?;
            let surface = self
                .texture(k)?
                .lock_surface
                .ok_or(TextureError::InvalidState)?;
            self.call(b.release_surface(surface))?;
            self.texture_mut(k).lock_surface = None;
        }
        Ok(())
    }
    fn close<B: TextureBackend + ?Sized>(
        &mut self,
        k: TextureKey,
        strings: &mut CStrings,
        b: &mut B,
    ) -> Result<(), TextureOperationError<<B as BufferBackend>::Error>> {
        self.preflight_close(k, b)?;
        let result = (|| {
            self.unlock(k, b)?;
            if self.texture(k)?.flags & 0x40 != 0 {
                self.remove_managed(k, b)?;
                let t = self.texture_mut(k);
                t.managed_record = None;
                t.graphics = None;
                t.managed_admitted = false;
                t.managed_prepared = false;
                t.managed_created = false;
            }

            if let Some(pixels) = self.texture(k)?.pixels {
                self.call(b.delete_pixels(pixels))?;
                self.texture_mut(k).pixels = None;
            }
            let t = self.texture_mut(k);
            t.width = Observed::Value(0);
            t.height = Observed::Value(0);
            t.format = Observed::Value(0);
            t.flags = 0;
            t.color_key = Observed::Value(0);
            t.memory_size = 0;
            let (file, alpha) = (t.file_name, t.alpha_file_name);
            string_result(strings.assign(file, Some(b""), b))?;
            self.texture_mut(k).name = Observed::Value(None);
            string_result(strings.assign(alpha, Some(b""), b))?;
            self.texture_mut(k).alpha_name = Observed::Value(None);
            if let Some(i) = self.cached.iter().position(|x| *x == k) {
                self.cached.swap_remove(i);
            }
            if let Some(i) = self.uncached.iter().position(|x| *x == k) {
                self.uncached.swap_remove(i);
            }
            if let Some(graphics) = self.texture(k)?.graphics {
                self.call(b.release_texture_graphics(graphics))?;
                self.texture_mut(k).graphics = None;
            }
            self.texture_mut(k).initialized = false;
            Ok(())
        })();
        if result.is_err() {
            self.poisoned = true;
        }
        result
    }
    fn destruct<B: TextureBackend + ?Sized>(
        &mut self,
        k: TextureKey,
        strings: &mut CStrings,
        b: &mut B,
    ) -> Result<(), TextureOperationError<<B as BufferBackend>::Error>> {
        self.preflight_close(k, b)?;
        let result = (|| {
            self.close(k, strings, b)?;
            let t = self.texture(k)?;
            let (alpha, file) = (t.alpha_file_name, t.file_name);
            string_result(strings.destruct_string(alpha, b))?;
            string_result(strings.destruct_string(file, b))?;
            self.texture_mut(k).state = TextureState::Destructed;
            Ok(())
        })();
        if result.is_err() {
            self.poisoned = true;
        }
        result
    }
    fn release<B: TextureBackend + ?Sized>(
        &mut self,
        k: TextureKey,
        material: bool,
        strings: &mut CStrings,
        b: &mut B,
    ) -> Result<u32, TextureOperationError<<B as BufferBackend>::Error>> {
        self.domain(k)?;
        let t = self.texture(k)?;
        if (if material {
            t.material_references
        } else {
            t.external_references
        }) == 0
        {
            return Err(TextureError::ReferenceOwned.into());
        }
        if t.references == 1 {
            self.preflight_close(k, b)?;
        }
        let t = self.texture_mut(k);
        t.references -= 1;
        if material {
            t.material_references -= 1;
        } else {
            t.external_references -= 1;
        }
        let remaining = t.references;
        if remaining != 0 {
            return Ok(remaining);
        }
        self.destruct(k, strings, b)?;
        self.slots[(k.slot - 1) as usize] = None;
        Ok(0)
    }
}
/// Concrete host integration. Private worlds protect material-held texture
/// references and embedded C_str fields from external release/mutation.
pub struct TextureResources {
    objects: ObjectResources,
    strings: CStrings,
    textures: Textures,
    external_strings: Vec<CStrKey>,
    next_texture_uid: u16,
    poisoned: bool,
}
impl TextureResources {
    pub fn new() -> Result<Self, TextureError> {
        let objects = ObjectResources::new()?;
        let identity = objects.managed().resources().identity();
        Ok(Self {
            objects,
            strings: CStrings::new()?,
            textures: Textures {
                identity,
                slots: Vec::new(),
                cached: Vec::new(),
                uncached: Vec::new(),
                poisoned: false,
                manager: TextureManager::new(identity),
            },
            external_strings: Vec::new(),
            next_texture_uid: 0,
            poisoned: false,
        })
    }
    pub fn objects(&self) -> &ObjectResources {
        &self.objects
    }
    pub fn strings(&self) -> &CStrings {
        &self.strings
    }
    pub fn texture(&self, k: TextureKey) -> Result<&ITexture, TextureError> {
        self.textures.texture(k)
    }
    pub fn cached(&self) -> &[TextureKey] {
        &self.textures.cached
    }
    pub fn uncached(&self) -> &[TextureKey] {
        &self.textures.uncached
    }
    pub fn is_poisoned(&self) -> bool {
        self.poisoned
            || self.objects.is_poisoned()
            || self.textures.poisoned
            || self.textures.manager.is_poisoned()
            || self.strings.is_poisoned()
    }
    fn available(&self) -> Result<(), TextureError> {
        if self.is_poisoned() {
            Err(TextureError::Poisoned)
        } else {
            Ok(())
        }
    }
    pub fn create_texture(&mut self) -> Result<TextureKey, TextureError> {
        self.available()?;
        let slot = u32::try_from(self.textures.slots.len())
            .ok()
            .and_then(|n| n.checked_add(1))
            .ok_or(TextureError::IdentityOverflow)?;
        self.textures
            .slots
            .try_reserve(1)
            .map_err(|_| TextureError::HostAllocation)?;
        self.strings.reserve_strings(2)?;
        let token = NEXT_TOKEN
            .try_update(Ordering::Relaxed, Ordering::Relaxed, |n| n.checked_add(1))
            .map_err(|_| TextureError::IdentityOverflow)?;
        let file = self.strings.create_null()?;
        let alpha = self.strings.create_null()?;
        self.textures.slots.push(Some(ITexture {
            uid: 0,
            graphics: None,
            lock_surface: None,
            initialized: false,
            references: 1,
            external_references: 1,
            material_references: 0,
            file_name: file,
            name: Observed::Unavailable,
            alpha_file_name: alpha,
            alpha_name: Observed::Unavailable,
            width: Observed::Unavailable,
            height: Observed::Unavailable,
            format: Observed::Unavailable,
            flags: 0,
            creation_flags: 0,
            color_key: Observed::Unavailable,
            pixels: None,
            levels: Observed::Unavailable,
            memory_size: 0,
            managed_record: None,
            state: TextureState::Live,
            token: vr::TextureKey(token),
            intake_installed: false,
            managed_admitted: false,
            managed_prepared: false,
            managed_created: false,
        }));
        Ok(TextureKey {
            arena: self.textures.identity,
            slot,
        })
    }
    fn check_view(bytes: Option<&[u8]>, offset: Option<u32>) -> Result<(), TextureError> {
        if let Some(offset) = offset {
            let bytes = bytes.ok_or(TextureError::InvalidNameView)?;
            let len = bytes.iter().position(|b| *b == 0).unwrap_or(bytes.len());
            if offset as usize > len {
                return Err(TextureError::InvalidNameView);
            }
        }
        Ok(())
    }
    /// Fresh intake adopts one reference per COM slot, a unique pixel block and
    /// independently owned names. After preflight, payload ownership transfers
    /// before string callbacks, and remains recorded on any subsequent error.
    /// It is not file loading or original Create.
    pub fn install_texture<B: TextureBackend + ?Sized>(
        &mut self,
        k: TextureKey,
        input: TextureIntake<'_>,
        b: &mut B,
    ) -> Result<(), TextureOperationError<<B as BufferBackend>::Error>> {
        self.available()?;
        self.textures.domain(k)?;
        let t = self.textures.live(k)?;
        if t.intake_installed
            || t.managed_admitted
            || t.managed_prepared
            || t.managed_created
            || t.references != 1
            || t.external_references != 1
        {
            return Err(TextureError::IntakeAlreadyInstalled.into());
        }
        if input.flags & 0xc0000040 != 0 {
            return Err(TextureError::ManagedUnsupported.into());
        }
        if input.graphics.is_some_and(|x| x.0 == 0)
            || input.lock_surface.is_some_and(|x| x.0 == 0)
            || input.pixels.is_some_and(|x| x.0 == 0)
        {
            return Err(TextureError::InvalidIdentity.into());
        }
        if input.pixels.is_some()
            && self
                .textures
                .slots
                .iter()
                .flatten()
                .any(|t| t.pixels == input.pixels)
        {
            return Err(TextureError::InvalidIdentity.into());
        }
        let alpha = match input.alpha_file_name {
            AlphaName::Null => None,
            AlphaName::Bytes(s) => Some(s),
            AlphaName::ShareFile => input.file_name,
        };
        Self::check_view(input.file_name, input.name_offset)?;
        Self::check_view(alpha, input.alpha_name_offset)?;
        if let Some(bytes) = input.file_name {
            CStrings::validate_source(bytes)?;
        }
        if let Some(bytes) = alpha {
            CStrings::validate_source(bytes)?;
        }
        let (file_key, alpha_key) = (t.file_name, t.alpha_file_name);
        // Ownership transfers here, before the first external string callback.
        // An interrupted intake retains these adopted handles diagnostically;
        // it never silently leaves them outside a poisoned arena's records.
        let t = self.textures.texture_mut(k);
        t.uid = input.uid;
        t.graphics = input.graphics;
        t.lock_surface = input.lock_surface;
        t.pixels = input.pixels;
        t.initialized = input.initialized;
        t.width = Observed::Value(input.width);
        t.height = Observed::Value(input.height);
        t.format = Observed::Value(input.format);
        t.flags = input.flags;
        t.creation_flags = input.creation_flags;
        t.color_key = Observed::Value(input.color_key);
        t.levels = Observed::Value(input.levels);
        t.memory_size = input.memory_size;
        t.intake_installed = true;
        let result = (|| {
            string_result(self.strings.assign(file_key, input.file_name, b))?;
            match input.alpha_file_name {
                AlphaName::ShareFile => {
                    string_result(self.strings.alias_into(alpha_key, file_key, b))?
                }
                _ => string_result(self.strings.assign(alpha_key, alpha, b))?,
            }
            let file_rep = self.strings.string(file_key)?.rep;
            let alpha_rep = self.strings.string(alpha_key)?.rep;
            let name = match input.name_offset {
                Some(offset) => Some(RepView {
                    rep: file_rep.ok_or(TextureError::IntakeAllocationRejected)?,
                    offset,
                }),
                None => None,
            };
            let alpha_name = match input.alpha_name_offset {
                Some(offset) => Some(RepView {
                    rep: alpha_rep.ok_or(TextureError::IntakeAllocationRejected)?,
                    offset,
                }),
                None => None,
            };
            t.name = Observed::Value(name);
            t.alpha_name = Observed::Value(alpha_name);
            t.intake_installed = true;
            Ok(())
        })();
        if result.is_err() {
            self.poisoned = true;
        }
        result
    }
    /// Host cache intake is unique per list; native duplicate-membership states
    /// that would leave a retired pointer after one removal are not admitted.
    pub fn register_cache(&mut self, k: TextureKey, list: CacheList) -> Result<(), TextureError> {
        self.available()?;
        self.textures.domain(k)?;
        let list = match list {
            CacheList::Cached => &mut self.textures.cached,
            CacheList::Uncached => &mut self.textures.uncached,
        };
        if list.contains(&k) {
            return Err(TextureError::DuplicateCache);
        }
        list.try_reserve(1)
            .map_err(|_| TextureError::HostAllocation)?;
        list.push(k);
        Ok(())
    }
    pub fn texture_manager(&self) -> &TextureManager {
        &self.textures.manager
    }
    fn scalar_allocations(&self) -> Result<Vec<u64>, TextureError> {
        let mut values = Vec::new();
        let count = self.strings.allocation_tokens().count() + self.textures.slots.len();
        values
            .try_reserve(count)
            .map_err(|_| TextureError::HostAllocation)?;
        values.extend(self.strings.allocation_tokens());
        values.extend(
            self.textures
                .slots
                .iter()
                .flatten()
                .filter_map(|t| t.pixels.map(|p| p.0)),
        );
        Ok(values)
    }
    /// Adopts explicit pointer-array storage. No constructor defaults are guessed;
    /// active seeded entries must already occupy its active prefix. Drop cannot
    /// free the final array; explicit whole-manager shutdown remains unsupported.
    pub fn configure_managed_registry(
        &mut self,
        input: RegistryIntake,
    ) -> Result<(), TextureError> {
        self.available()?;
        let forbidden = self.scalar_allocations()?;
        self.textures
            .manager
            .configure_registry(input, &forbidden)?;
        Ok(())
    }
    /// Host caller preparation only: flags/create_flags are assigned separately
    /// from Add, which never writes them or initialized. Accepts low flags with
    /// managed0x40 optional; fresh flags0 supports direct Add/remove diagnostics.
    /// No prior texture payload/weak links may be overwritten.
    pub fn prepare_managed_texture(
        &mut self,
        key: TextureKey,
        flags: u32,
    ) -> Result<(), TextureError> {
        self.available()?;
        let t = self.textures.live(key)?;
        if flags & 0xc0000000 != 0
            || t.managed_prepared
            || t.managed_created
            || t.managed_admitted
            || t.intake_installed
            || t.references != 1
            || t.external_references != 1
            || t.graphics.is_some()
            || t.lock_surface.is_some()
            || t.pixels.is_some()
            || t.managed_record.is_some()
            || self.textures.manager.has_links(key)
        {
            return Err(TextureError::ManagedUnsupported);
        }
        let t = self.textures.texture_mut(key);
        t.flags = flags;
        t.creation_flags = flags;
        t.managed_prepared = true;
        Ok(())
    }
    /// Original diagnostic-supported AddTextureToTextureManager (RVA0x7ad20).
    /// Source is raw bytes excluding NUL, length5..253. Formats and registry are
    /// serialized stable snapshots: callback reentry/global mutation is excluded.
    /// Caller state preparation is separate; this entry leaves flags/init intact.
    /// Record/list allocation None is host unsupported+poison, filename None is
    /// genuine false after record delete/diagnostic. After effects start, errors
    /// retain all published/pending ownership without rollback.
    #[allow(clippy::too_many_arguments)]
    pub fn add_texture_to_texture_manager<B: TextureBackend + ?Sized>(
        &mut self,
        key: TextureKey,
        name: &[u8],
        flags: u32,
        formats: CreationFormats,
        b: &mut B,
    ) -> Result<bool, TextureOperationError<<B as BufferBackend>::Error>> {
        self.available()?;
        let t = self.textures.live(key)?;
        if !t.managed_prepared
            || t.managed_created
            || t.managed_record.is_some()
            || self.textures.manager.has_links(key)
        {
            return Err(TextureError::ManagedUnsupported.into());
        }
        self.textures.manager.preflight_add(name)?;
        let forbidden = self.scalar_allocations()?;
        let effects = b
            .managed_texture_effects()
            .ok_or(TextureError::ManagedUnsupported)?;
        if effects.creation_effects().is_none() {
            return Err(TextureError::ManagedUnsupported.into());
        }
        let t = self.textures.slots[(key.slot - 1) as usize]
            .as_mut()
            .unwrap();
        self.textures
            .manager
            .add(key, name, flags, formats, &forbidden, effects, |record| {
                t.graphics = None;
                t.managed_record = Some(record);
                t.managed_created = true;
                t.managed_admitted = t.flags & 0x40 != 0;
            })
            .map_err(TextureOperationError::Manager)
    }
    /// Atomic seeded-world ownership intake, not Add/Request/worker execution.
    /// Existing texture graphics must be null: pool graphics are adopted as
    /// separately owned references, then the texture receives only a borrow.
    pub fn install_managed_world(&mut self, input: ManagedWorldIntake) -> Result<(), TextureError> {
        self.install_managed_world_inner(input, false)
    }
    /// Explicit cleanup-world intake. Unlike normal world intake, permits live
    /// pool owners whose loaded bit is already clear. All ownership, allocation,
    /// queue and lifetime guards remain; removal guards are unchanged.
    pub fn install_managed_unload_world(
        &mut self,
        input: ManagedWorldIntake,
    ) -> Result<(), TextureError> {
        self.install_managed_world_inner(input, true)
    }
    fn install_managed_world_inner(
        &mut self,
        input: ManagedWorldIntake,
        allow_unloaded_owners: bool,
    ) -> Result<(), TextureError> {
        self.available()?;
        for binding in &input.bindings {
            let t = self.textures.live(binding.texture)?;
            if t.managed_admitted
                || t.managed_prepared
                || t.managed_created
                || t.graphics.is_some()
                || t.managed_record.is_some()
                || t.flags & 0xc0000040 != 0
            {
                return Err(TextureError::ManagedUnsupported);
            }
        }
        // These scalar allocations share the backend's unique live-allocation
        // identity domain. Never adopt a buffer already owned by C_str/pixels.
        let aliases = |raw: u64| {
            self.strings.owns_allocation(raw)
                || self
                    .textures
                    .slots
                    .iter()
                    .flatten()
                    .any(|t| t.pixels.is_some_and(|p| p.0 == raw))
        };
        for record in &input.records {
            if aliases(record.allocation.0) || record.file_name.is_some_and(|a| aliases(a.0)) {
                return Err(ManagerError::InvalidIdentity.into());
            }
        }
        let bindings = self
            .textures
            .manager
            .install(input, allow_unloaded_owners)?;
        for binding in bindings {
            let t = self.textures.texture_mut(binding.texture);
            t.flags = binding.flags;
            t.managed_record = binding.record;
            t.graphics = binding.graphics;
            t.managed_admitted = true;
        }
        Ok(())
    }
    /// Finite Request producer (upstream working name), PC RVA0x7a910.
    /// Returns current availability; enqueueing returns false. Frame is copied
    /// bit-for-bit to record+0x10 before testing loaded/queued/full state.
    pub fn request_texture<B: TextureBackend + ?Sized>(
        &mut self,
        key: TextureKey,
        frame_counter: u32,
        b: &mut B,
    ) -> Result<bool, TextureOperationError<<B as BufferBackend>::Error>> {
        self.available()?;
        let t = self.textures.live(key)?;
        if t.flags & 0x40 == 0 {
            return Ok(true);
        }
        let record = t.managed_record;
        let effects = b
            .managed_texture_effects()
            .ok_or(TextureError::ManagedUnsupported)?;
        let flags = &mut self.textures.slots[(key.slot - 1) as usize]
            .as_mut()
            .unwrap()
            .flags;
        self.textures
            .manager
            .request(key, record, flags, frame_counter, effects)
            .map_err(TextureOperationError::Manager)
    }
    /// Admits typed fields from existing backend record storage for the worker.
    pub fn configure_managed_worker_records(
        &mut self,
        input: &[(
            crate::texture_manager::RecordId,
            crate::texture_manager::ManagedRecordFields,
        )],
    ) -> Result<(), TextureError> {
        self.available()?;
        self.textures.manager.configure_worker_records(input)?;
        Ok(())
    }
    /// Complete finite scheduled RenderThreadProc (upstream working name),
    /// PC RVA0x7a9b0. Requires an explicit terminating backend running schedule.
    pub fn run_managed_texture_worker<B: TextureBackend + ?Sized>(
        &mut self,
        input: crate::texture_manager::WorkerInput,
        b: &mut B,
    ) -> Result<u32, TextureOperationError<<B as BufferBackend>::Error>> {
        self.available()?;
        for key in self.textures.manager.unconsumed_queue_owners().chain(
            self.textures
                .manager
                .pools()
                .iter()
                .flatten()
                .filter_map(|s| s.owner),
        ) {
            self.textures.live(key)?;
        }
        let forbidden = self.scalar_allocations()?;
        let effects = b
            .managed_texture_effects()
            .ok_or(TextureError::ManagedUnsupported)?;
        self.textures
            .manager
            .worker(input, &forbidden, &mut self.textures.slots, effects)
            .map_err(TextureOperationError::Manager)
    }
    /// Adopts release-specific system references and native pool-array storage.
    pub fn configure_managed_release(
        &mut self,
        input: crate::texture_manager::ManagedReleaseIntake,
    ) -> Result<(), TextureError> {
        self.available()?;
        let forbidden = self.scalar_allocations()?;
        self.textures.manager.configure_release(input, &forbidden)?;
        Ok(())
    }
    /// Finite RestoreManagedTextures (upstream working name), PC RVA0x7a710.
    pub fn restore_managed_textures<B: TextureBackend + ?Sized>(
        &mut self,
        input: crate::texture_manager::RestoreInput,
        b: &mut B,
    ) -> Result<(), TextureOperationError<<B as BufferBackend>::Error>> {
        self.available()?;
        for owner in self
            .textures
            .manager
            .pools()
            .iter()
            .flatten()
            .filter_map(|s| s.owner)
        {
            self.textures.live(owner)?;
        }
        let forbidden = self.scalar_allocations()?;
        let effects = b
            .managed_texture_effects()
            .ok_or(TextureError::ManagedUnsupported)?;
        let slots = &mut self.textures.slots;
        self.textures
            .manager
            .restore(
                input,
                &forbidden,
                |owner| {
                    slots[(owner.slot - 1) as usize].as_mut().unwrap().flags &= 0x7fffffff;
                },
                effects,
            )
            .map_err(TextureOperationError::Manager)
    }
    /// Finite ReleaseManagedTextures (upstream working name), PC RVA0x7a610.
    /// Borrowed texture graphics, records and queue entries survive teardown.
    pub fn release_managed_textures<B: TextureBackend + ?Sized>(
        &mut self,
        b: &mut B,
    ) -> Result<(), TextureOperationError<<B as BufferBackend>::Error>> {
        self.available()?;
        for owner in self
            .textures
            .manager
            .pools()
            .iter()
            .flatten()
            .filter_map(|s| s.owner)
        {
            self.textures.live(owner)?;
        }
        let effects = b
            .managed_texture_effects()
            .ok_or(TextureError::ManagedUnsupported)?;
        let slots = &mut self.textures.slots;
        self.textures
            .manager
            .release(
                |owner| {
                    slots[(owner.slot - 1) as usize].as_mut().unwrap().flags &= 0x7fffffff;
                },
                effects,
            )
            .map_err(TextureOperationError::Manager)
    }
    /// Standalone UnloadManagedTextures (upstream working name), PC RVA0x7afe0.
    /// Clears loaded flags and weak owners only; borrowed graphics survive.
    pub fn unload_managed_textures<B: TextureBackend + ?Sized>(
        &mut self,
        b: &mut B,
    ) -> Result<(), TextureOperationError<<B as BufferBackend>::Error>> {
        self.available()?;
        // Cleanup accepts already-unloaded owners, but never dead identities.
        for owner in self
            .textures
            .manager
            .pools()
            .iter()
            .flatten()
            .filter_map(|s| s.owner)
        {
            self.textures.live(owner)?;
        }
        let effects = b
            .managed_texture_effects()
            .ok_or(TextureError::ManagedUnsupported)?;
        let slots = &mut self.textures.slots;
        self.textures
            .manager
            .unload(
                |owner| {
                    slots[(owner.slot - 1) as usize].as_mut().unwrap().flags &= 0x7fffffff;
                },
                effects,
            )
            .map_err(TextureOperationError::Manager)
    }
    /// Original manager-removal projection. It preserves the texture's raw
    /// managed-record and borrowed graphics pointers, including stale identity.
    pub fn remove_managed_texture<B: TextureBackend + ?Sized>(
        &mut self,
        k: TextureKey,
        b: &mut B,
    ) -> Result<bool, TextureOperationError<<B as BufferBackend>::Error>> {
        self.available()?;
        self.textures.remove_managed(k, b)
    }
    pub fn retain_texture(&mut self, k: TextureKey) -> Result<(), TextureError> {
        self.available()?;
        self.textures.retain(k, false)
    }
    pub fn release_texture<B: TextureBackend + ?Sized>(
        &mut self,
        k: TextureKey,
        b: &mut B,
    ) -> Result<u32, TextureOperationError<<B as BufferBackend>::Error>> {
        self.available()?;
        self.textures.release(k, false, &mut self.strings, b)
    }
    pub fn unlock_texture<B: TextureBackend + ?Sized>(
        &mut self,
        k: TextureKey,
        b: &mut B,
    ) -> Result<(), TextureOperationError<<B as BufferBackend>::Error>> {
        self.available()?;
        self.textures.domain(k)?;
        self.textures.unlock(k, b)
    }
    pub fn close_texture<B: TextureBackend + ?Sized>(
        &mut self,
        k: TextureKey,
        b: &mut B,
    ) -> Result<(), TextureOperationError<<B as BufferBackend>::Error>> {
        self.available()?;
        self.textures.close(k, &mut self.strings, b)
    }
    fn req_value<T: Copy>(v: Observed<T>) -> Result<T, TextureError> {
        match v {
            Observed::Value(x) => Ok(x),
            _ => Err(TextureError::InvalidState),
        }
    }
    /// Original `Duplicate` projection, PC RVA 0x75d10 (vtable slot 1).
    /// Order-exact: Close(dst); null/uninit src returns I3D_OK with no
    /// further effects; flags/create-flags/C_str shares/dims/colorkey;
    /// pixels clone (clean I3DERR_OUTOFMEM, effects retained); levels and
    /// memsize; graphics duplicate + level copies (absent source graphics
    /// is InvalidState; a refused device allocation is HostAllocation
    /// instead of the native null-dereference; effects retained in both
    /// cases); uncached push; init=true; Preload. Returns the LS3D_RESULT
    /// code, never faults.
    pub fn duplicate_texture<B: TextureBackend + ?Sized>(
        &mut self,
        dst: TextureKey,
        src: Option<TextureKey>,
        b: &mut B,
    ) -> Result<u32, TextureOperationError<<B as BufferBackend>::Error>> {
        self.available()?;
        self.textures.close(dst, &mut self.strings, b)?;
        let Some(src) = src else { return Ok(I3D_OK) };
        self.textures.live(src)?;
        if !self.textures.texture(src)?.initialized {
            return Ok(I3D_OK);
        }
        // Scalar snapshot before any mutation; reads happen when the original
        // reads them (flags/names first, dims/pixels next, levels last).
        let snap = {
            let t = self.textures.texture(src)?;
            (
                t.flags,
                t.creation_flags,
                t.file_name,
                t.alpha_file_name,
                t.name,
                t.alpha_name,
                t.width,
                t.height,
                t.color_key,
                t.pixels,
                t.levels,
                t.memory_size,
                t.graphics,
                t.format,
            )
        };
        let result = (|| {
            let d = self.textures.texture_mut(dst);
            d.flags = snap.0;
            d.creation_flags = snap.1;
            // C_str refcount-share: alias the source reps, copying the
            // basename views onto the shared bytes.
            let (dst_file, dst_alpha) = {
                let d = self.textures.texture(dst)?;
                (d.file_name, d.alpha_file_name)
            };
            let src_file_rep = self.strings.string(snap.2)?.rep;
            if src_file_rep.is_some() {
                string_result(self.strings.alias_into(dst_file, snap.2, b))?;
            } else {
                string_result(self.strings.assign(dst_file, None, b))?;
            }
            let src_alpha_rep = self.strings.string(snap.3)?.rep;
            if src_alpha_rep.is_some() {
                string_result(self.strings.alias_into(dst_alpha, snap.3, b))?;
            } else {
                string_result(self.strings.assign(dst_alpha, None, b))?;
            }
            let d = self.textures.texture_mut(dst);
            d.name = snap.4;
            d.alpha_name = snap.5;
            d.width = snap.6;
            d.height = snap.7;
            d.color_key = snap.8;
            let (w, h) = (Self::req_value(snap.6)?, Self::req_value(snap.7)?);
            if let Some(src_pixels) = snap.9 {
                let bytes = (w as u32).wrapping_mul(h as u32).wrapping_mul(4);
                let fx = b.duplicate_effects().ok_or(TextureError::HostAllocation)?;
                let cloned = self.textures.call(fx.clone_pixels(src_pixels, bytes))?;
                let Some(cloned) = cloned else {
                    return Ok(I3DERR_OUTOFMEM);
                };
                self.textures.texture_mut(dst).pixels = Some(cloned);
            }
            let d = self.textures.texture_mut(dst);
            d.levels = snap.10;
            d.memory_size = snap.11;
            let format = Self::req_value(snap.13)?;
            let src_graphics = snap.12.ok_or(TextureError::InvalidState)?;
            let levels = Self::req_value(snap.10)?;
            let fx = b.duplicate_effects().ok_or(TextureError::HostAllocation)?;
            let dst_graphics =
                self.textures
                    .call(fx.duplicate_graphics(src_graphics, w, h, levels, format))?;
            let Some(dst_graphics) = dst_graphics else {
                return Err(TextureError::HostAllocation.into());
            };
            self.textures.texture_mut(dst).graphics = Some(dst_graphics);
            if levels != 0 {
                let fx = b.duplicate_effects().ok_or(TextureError::HostAllocation)?;
                self.textures
                    .call(fx.copy_graphics_levels(src_graphics, dst_graphics, levels))?;
            }
            self.register_cache(dst, CacheList::Uncached)?;
            self.textures.texture_mut(dst).initialized = true;
            let fx = b.duplicate_effects().ok_or(TextureError::HostAllocation)?;
            self.textures.call(fx.preload_texture(dst_graphics))?;
            Ok(I3D_OK)
        })();
        if result.is_err() {
            self.poisoned = true;
            self.textures.poisoned = true;
        }
        result
    }
    /// Original `Reload` stub, PC RVA 0x75f30 (vtable slot 5). The 5-insn
    /// body never reads `this`: no key, no state access, single log side
    /// effect, single `I3DERR_UNSUPPORTED` return. Infallible by construction.
    pub fn reload_texture<B: TextureBackend + ?Sized>(&self, b: &mut B) -> u32 {
        b.log_diagnostic(TextureDiagnostic::ReloadNotImplemented);
        I3DERR_UNSUPPORTED
    }
    /// Original `IsInit`, PC RVA 0x78670 (vtable slot 3): direct `m_Init`
    /// read (this+0x10, AL only; upper EAX preserved for callers).
    pub fn is_texture_init(&self, k: TextureKey) -> Result<bool, TextureError> {
        Ok(self.textures.texture(k)?.initialized)
    }
    /// Evidenced format to TGA-bits table (jump table at 0x1007911c with
    /// index bytes at 0x1007912c): 20->24, 21/22/26->32, 23/24/25->16,
    /// 50->24, else 0 (refuse).
    fn tga_bits_per_pixel(format: u32) -> u8 {
        match format {
            D3DFMT_A8R8G8B8 | D3DFMT_X8R8G8B8 | D3DFMT_A4R4G4B4 => 32,
            D3DFMT_R5G6B5 | D3DFMT_X1R5G5B5 | D3DFMT_A1R5G5B5 => 16,
            D3DFMT_R8G8B8 | D3DFMT_L8 => 24,
            _ => 0,
        }
    }
    /// Original `SaveToTGA`, PC RVA 0x78e40 (vtable slot 13). Level-0
    /// snapshot to uncompressed TGA: DXT1-5 refuse with the
    /// (typo-preserving) log line; R5G6B5 and A4R4G4B4 convert bit-exact
    /// (`(c>>1)&0x7fe0|(c&0x1f)`; nibble-spread `SHL 4` tail); rows run
    /// bottom-up with pitch; `dtaClose` precedes `Unlock`; lock failure keeps
    /// the file open. Zero dimensions write a header-only file and return
    /// true (host extent guard replaces the original's out-of-bounds read).
    pub fn save_texture_to_tga<B: TextureBackend + ?Sized>(
        &mut self,
        k: TextureKey,
        name: &[u8],
        b: &mut B,
    ) -> Result<bool, TextureOperationError<<B as BufferBackend>::Error>> {
        self.available()?;
        let t = self.textures.live(k)?;
        let (format, width, height, graphics) = (t.format, t.width, t.height, t.graphics);
        let format = Self::req_value(format)?;
        if matches!(
            format,
            D3DFMT_DXT1 | D3DFMT_DXT2 | D3DFMT_DXT3 | D3DFMT_DXT4 | D3DFMT_DXT5
        ) {
            b.log_diagnostic(TextureDiagnostic::TgaCompressedPixelFormat(name.to_vec()));
            return Ok(false);
        }
        let (width, height) = (Self::req_value(width)?, Self::req_value(height)?);
        let bpp = Self::tga_bits_per_pixel(format);
        let mut header = [0u8; 18];
        header[2] = 2;
        header[12..14].copy_from_slice(&width.to_le_bytes());
        header[14..16].copy_from_slice(&height.to_le_bytes());
        header[16] = bpp;
        let result = (|| {
            let fx = b.tga_effects().ok_or(TextureError::HostAllocation)?;
            let Some(file) = self.textures.call(fx.open_tga_write(name))? else {
                b.log_diagnostic(TextureDiagnostic::TgaCannotCreateFile(name.to_vec()));
                return Ok(false);
            };
            self.textures.call(fx.write_tga(file, &header))?;
            let graphics = graphics.ok_or(TextureError::InvalidState)?;
            let lock = self.textures.call(fx.lock_level_zero(graphics))?;
            let TgaLevelLock::Locked { data, pitch } = lock else {
                b.log_diagnostic(TextureDiagnostic::TgaCannotLockTexture);
                return Ok(false);
            };
            // Host extent guard (no native equivalent; the original would
            // read out of bounds). Unlock + close before the clean error.
            // Converted formats read 2 input bytes per pixel; direct rows
            // read the TGA row width.
            let row_bytes = (u32::from(bpp) / 8) * u32::from(width);
            let in_row = if format == D3DFMT_R5G6B5 || format == D3DFMT_A4R4G4B4 {
                u32::from(width) * 2
            } else {
                row_bytes
            };
            let ok = u32::from(height)
                .checked_sub(1)
                .and_then(|h| h.checked_mul(pitch))
                .and_then(|start| start.checked_add(in_row))
                .is_some_and(|end| (end as usize) <= data.len())
                || height == 0;
            if !ok {
                self.textures.call(fx.unlock_level_zero(graphics))?;
                self.textures.call(fx.close_tga(file))?;
                return Err(TextureError::InvalidState.into());
            }
            let mut row16 = vec![0u16; width as usize];
            let mut row32 = vec![0u32; width as usize];
            for y in 0..height as usize {
                let o = (height as usize - 1 - y) * pitch as usize;
                let row = &data[o..];
                if format == D3DFMT_R5G6B5 {
                    for (x, slot) in row16.iter_mut().enumerate() {
                        let c = u16::from_le_bytes([row[x * 2], row[x * 2 + 1]]);
                        *slot = ((c >> 1) & 0x7fe0) | (c & 0x1f);
                    }
                    let mut bytes = Vec::with_capacity(row16.len() * 2);
                    for v in &row16 {
                        bytes.extend_from_slice(&v.to_le_bytes());
                    }
                    self.textures.call(fx.write_tga(file, &bytes))?;
                } else if format == D3DFMT_A4R4G4B4 {
                    for (x, slot) in row32.iter_mut().enumerate() {
                        let c = u16::from_le_bytes([row[x * 2], row[x * 2 + 1]]);
                        *slot = (((c & 0xf000) as u32) << 16)
                            | (((c & 0x0f00) as u32) << 12)
                            | (((c & 0x00f0) as u32) << 8)
                            | (((c & 0x000f) as u32) << 4);
                    }
                    let mut bytes = Vec::with_capacity(row32.len() * 4);
                    for v in &row32 {
                        bytes.extend_from_slice(&v.to_le_bytes());
                    }
                    self.textures.call(fx.write_tga(file, &bytes))?;
                } else {
                    let n = row_bytes as usize;
                    self.textures.call(fx.write_tga(file, &row[..n]))?;
                }
            }
            drop(row16);
            drop(row32);
            self.textures.call(fx.close_tga(file))?;
            self.textures.call(fx.unlock_level_zero(graphics))?;
            Ok(true)
        })();
        if result.is_err() {
            self.poisoned = true;
            self.textures.poisoned = true;
        }
        result
    }
    /// Original `m_TryPresavedDXT` payload loop, PC RVA 0x78190 (upstream
    /// working name, NOT original). LS3DF.dll SHA-256
    /// e211c85009440d6c032f2074d79184f074a9a046574648745c2594b4cef178a6.
    /// REA provenance (provider ghidra, same SHA): dossier ev_b6a92418
    /// (body 0x10078190-0x10078423, 660B/20BB/222 insn), assembly
    /// ev_a85415b5, truncated decompiler ev_8fbef404.
    /// Filename probe reuses [`presaved_dxt_filename`]; the payload order is
    /// exact: open (None = `DTA_INVALID_HANDLE`, clean miss, no close) ->
    /// magic `D,X,T` (4B read, first 3 compared; REA asm @0x100782ea/f9/04)
    /// -> version u16le == 9 (@0x1007831f; mafia-re ITexture.cpp:78) ->
    /// dims two i32le vs u16 width/height (@0x10078340-56) -> dead FILETIME
    /// 8B read, plus a second dead 8B read iff `dxt == PRESAVED_DXT3`
    /// (@0x1007835c/69-7b; values never compared: no `CompareFileTime`
    /// edge) -> `m_MemSize = 0` -> per level 0..levels:
    /// `presaved_level_size` (GetSurfaceLevel/GetDesc projection,
    /// @0x1007839c/ab), `wrapping_add` into `memory_size` (native plain ADD
    /// @0x100783b7, wraps by construction), exact-size `read_presaved`
    /// (native unchecked `dtaRead` @0x100783d8; short data is a backend
    /// error per the [`TexturePresavedEffects`] contract),
    /// `write_presaved_level` (LockRect/`dtaRead`/UnlockRect triple as one
    /// ordered effect; the original checks no lock status, @0x100783ca-d8,
    /// so the trait offers no lock-failure path) -> close -> true. Any
    /// header miss closes the stream and returns false (@0x1007840f);
    /// backend errors poison like the sibling TGA/duplicate ports. Ghidra
    /// pseudocode truncates after the version read, so assembly is primary.
    pub fn try_presaved_dxt<B: TextureBackend + ?Sized>(
        &mut self,
        key: TextureKey,
        name: &[u8],
        alpha_name: Option<&[u8]>,
        dxt: u8,
        b: &mut B,
    ) -> Result<bool, TextureOperationError<<B as BufferBackend>::Error>> {
        self.available()?;
        let t = self.textures.live(key)?;
        // Pure scalar snapshot before effects. The DXT path never reads
        // m_Format, so format stays out of the snapshot.
        let (width, height, levels, flags, graphics) = (
            Self::req_value(t.width)?,
            Self::req_value(t.height)?,
            Self::req_value(t.levels)?,
            t.flags,
            t.graphics,
        );
        let result = (|| {
            let half = flags & ITC_HALF != 0;
            let filename = presaved_dxt_filename(name, alpha_name, levels, half, dxt)
                .map_err(presaved_name_error)?;
            let fx = b.presaved_effects().ok_or(TextureError::HostAllocation)?;
            let Some(file) = self.textures.call(fx.open_presaved(&filename))? else {
                return Ok(false);
            };
            let mut magic = [0u8; 4];
            let op = self.textures.call(fx.read_presaved(file, &mut magic));
            self.textures.close_presaved_on_error(fx, file, op)?;
            if magic[0] != b'D' || magic[1] != b'X' || magic[2] != b'T' {
                self.textures.call(fx.close_presaved(file))?;
                return Ok(false);
            }
            let mut version = [0xffu8; 2];
            let op = self.textures.call(fx.read_presaved(file, &mut version));
            self.textures.close_presaved_on_error(fx, file, op)?;
            if u16::from_le_bytes(version) != PRESAVED_DXT_VERSION {
                self.textures.call(fx.close_presaved(file))?;
                return Ok(false);
            }
            let mut dims = [0u8; 8];
            let op = self.textures.call(fx.read_presaved(file, &mut dims));
            self.textures.close_presaved_on_error(fx, file, op)?;
            // Exact-size arrays: infallible by construction (expect, not a
            // fabricated allocation error).
            let (sx, sy) = (
                i32::from_le_bytes(
                    dims[0..4]
                        .try_into()
                        .expect("presaved dims are exact-size arrays"),
                ),
                i32::from_le_bytes(
                    dims[4..8]
                        .try_into()
                        .expect("presaved dims are exact-size arrays"),
                ),
            );
            if sx != i32::from(width) || sy != i32::from(height) {
                self.textures.call(fx.close_presaved(file))?;
                return Ok(false);
            }
            // Dead FILETIME reads, preserved as effects: the payload is
            // issued and discarded, never compared.
            let mut file_time = [0u8; 8];
            let op = self.textures.call(fx.read_presaved(file, &mut file_time));
            self.textures.close_presaved_on_error(fx, file, op)?;
            if dxt == PRESAVED_DXT3 {
                let mut file_alpha_time = [0u8; 8];
                let op = self
                    .textures
                    .call(fx.read_presaved(file, &mut file_alpha_time));
                self.textures.close_presaved_on_error(fx, file, op)?;
            }
            self.textures.texture_mut(key).memory_size = 0;
            // Deferred to loop entry, as in the original: zero levels never
            // touch the device handle, so a missing one still returns true.
            // A missing handle with levels to load closes the stream before
            // the clean rejection (same close-then-error order as the OOM
            // path below; native always has a surface here).
            if levels == 0 {
                self.textures.call(fx.close_presaved(file))?;
                return Ok(true);
            }
            let Some(graphics) = graphics else {
                self.textures.call(fx.close_presaved(file))?;
                return Err(TextureError::InvalidState.into());
            };
            for level in 0..levels {
                let op = self.textures.call(fx.presaved_level_size(graphics, level));
                let size = self.textures.close_presaved_on_error(fx, file, op)?;
                let t = self.textures.texture_mut(key);
                t.memory_size = t.memory_size.wrapping_add(size);
                let mut bytes = Vec::new();
                if bytes.try_reserve_exact(size as usize).is_err() {
                    self.textures.call(fx.close_presaved(file))?;
                    return Err(TextureError::HostAllocation.into());
                }
                bytes.resize(size as usize, 0);
                let op = self.textures.call(fx.read_presaved(file, &mut bytes));
                self.textures.close_presaved_on_error(fx, file, op)?;
                let op = self
                    .textures
                    .call(fx.write_presaved_level(graphics, level, &bytes));
                self.textures.close_presaved_on_error(fx, file, op)?;
            }
            self.textures.call(fx.close_presaved(file))?;
            Ok(true)
        })();
        if result.is_err() {
            self.poisoned = true;
            self.textures.poisoned = true;
        }
        result
    }
    /// Original `m_TryPresaved_555_565` payload loop, PC RVA 0x78430
    /// (upstream working name, NOT original). Same shape as
    /// REA provenance (provider ghidra, same SHA): dossier ev_bfb86613
    /// (body 0x10078430-0x10078661, 562B/18BB/195 insn), assembly
    /// ev_b509057d, truncated decompiler ev_335861ec.
    /// [`TextureResources::try_presaved_dxt`] with the 16-bit header:
    /// magic `T,E,X` (@0x10078541/4c/57), version u16le == 1 (@0x10078577;
    /// mafia-re ITexture.cpp:82), one dead FILETIME 8B read (@0x100785b4;
    /// no `CompareFileTime` edge), and the `.565`/`.555` probe from
    /// [`presaved_555_filename`] (R5G6B5 select, `CMP EDX,0x17`
    /// @0x100784fa). The surface format comes from the record (native
    /// `m_Format`; there is no format parameter natively). Level loop and
    /// tails mirror the DXT entry (@0x100785dc-2c, close tails
    /// @0x10078638/4d).
    pub fn try_presaved_555_565<B: TextureBackend + ?Sized>(
        &mut self,
        key: TextureKey,
        name: &[u8],
        b: &mut B,
    ) -> Result<bool, TextureOperationError<<B as BufferBackend>::Error>> {
        self.available()?;
        let t = self.textures.live(key)?;
        let (width, height, levels, flags, format, graphics) = (
            Self::req_value(t.width)?,
            Self::req_value(t.height)?,
            Self::req_value(t.levels)?,
            t.flags,
            Self::req_value(t.format)?,
            t.graphics,
        );
        let result = (|| {
            let half = flags & ITC_HALF != 0;
            let filename =
                presaved_555_filename(name, levels, half, format).map_err(presaved_name_error)?;
            let fx = b.presaved_effects().ok_or(TextureError::HostAllocation)?;
            let Some(file) = self.textures.call(fx.open_presaved(&filename))? else {
                return Ok(false);
            };
            let mut magic = [0u8; 4];
            let op = self.textures.call(fx.read_presaved(file, &mut magic));
            self.textures.close_presaved_on_error(fx, file, op)?;
            if magic[0] != b'T' || magic[1] != b'E' || magic[2] != b'X' {
                self.textures.call(fx.close_presaved(file))?;
                return Ok(false);
            }
            let mut version = [0xffu8; 2];
            let op = self.textures.call(fx.read_presaved(file, &mut version));
            self.textures.close_presaved_on_error(fx, file, op)?;
            if u16::from_le_bytes(version) != PRESAVED_TEX_VERSION {
                self.textures.call(fx.close_presaved(file))?;
                return Ok(false);
            }
            let mut dims = [0u8; 8];
            let op = self.textures.call(fx.read_presaved(file, &mut dims));
            self.textures.close_presaved_on_error(fx, file, op)?;
            // Exact-size arrays: infallible by construction (expect, not a
            // fabricated allocation error).
            let (sx, sy) = (
                i32::from_le_bytes(
                    dims[0..4]
                        .try_into()
                        .expect("presaved dims are exact-size arrays"),
                ),
                i32::from_le_bytes(
                    dims[4..8]
                        .try_into()
                        .expect("presaved dims are exact-size arrays"),
                ),
            );
            if sx != i32::from(width) || sy != i32::from(height) {
                self.textures.call(fx.close_presaved(file))?;
                return Ok(false);
            }
            // Dead FILETIME read, preserved as an effect.
            let mut file_time = [0u8; 8];
            let op = self.textures.call(fx.read_presaved(file, &mut file_time));
            self.textures.close_presaved_on_error(fx, file, op)?;
            self.textures.texture_mut(key).memory_size = 0;
            // Zero levels return true without touching the device handle
            // (same deferred check as the DXT loop entry).
            if levels == 0 {
                self.textures.call(fx.close_presaved(file))?;
                return Ok(true);
            }
            let Some(graphics) = graphics else {
                self.textures.call(fx.close_presaved(file))?;
                return Err(TextureError::InvalidState.into());
            };
            for level in 0..levels {
                let op = self.textures.call(fx.presaved_level_size(graphics, level));
                let size = self.textures.close_presaved_on_error(fx, file, op)?;
                let t = self.textures.texture_mut(key);
                t.memory_size = t.memory_size.wrapping_add(size);
                let mut bytes = Vec::new();
                if bytes.try_reserve_exact(size as usize).is_err() {
                    self.textures.call(fx.close_presaved(file))?;
                    return Err(TextureError::HostAllocation.into());
                }
                bytes.resize(size as usize, 0);
                let op = self.textures.call(fx.read_presaved(file, &mut bytes));
                self.textures.close_presaved_on_error(fx, file, op)?;
                let op = self
                    .textures
                    .call(fx.write_presaved_level(graphics, level, &bytes));
                self.textures.close_presaved_on_error(fx, file, op)?;
            }
            self.textures.call(fx.close_presaved(file))?;
            Ok(true)
        })();
        if result.is_err() {
            self.poisoned = true;
            self.textures.poisoned = true;
        }
        result
    }
    /// callbacks (host analog of the `m_pLockSurface` early-NULL); else
    /// GetSurfaceLevel then LockRect with `LOCK_FLAG_NO_DIRTY_UPDATE`,
    /// publishing pitch and bits. No dirty update here.
    pub fn surface_lock<S: TextureSurfaceSink>(
        &mut self,
        graphics: TextureGraphics,
        rect: Option<Rect>,
        level: u16,
        sink: &mut S,
    ) -> Result<Option<(u32, u64)>, TextureOperationError<S::Error>> {
        self.available()?;
        if graphics.0 == 0 {
            return Ok(None);
        }
        let Some(surface) = self
            .textures
            .call(sink.get_surface_level(graphics, level))?
        else {
            return Ok(None);
        };
        let Some(mapping) =
            self.textures
                .call(sink.lock_surface(surface, rect, LOCK_FLAG_NO_DIRTY_UPDATE))?
        else {
            return Ok(None);
        };
        Ok(Some((mapping.pitch, mapping.mapping)))
    }
    /// Original `AddDirtyRect`, PC RVA 0x78850: pure tailcall forward; the
    /// sink code returns verbatim and the rect pointer passes untouched.
    pub fn surface_add_dirty<S: TextureSurfaceSink>(
        &mut self,
        graphics: TextureGraphics,
        rect: Option<Rect>,
        sink: &mut S,
    ) -> Result<i32, TextureOperationError<S::Error>> {
        self.available()?;
        self.textures.call(sink.add_dirty_rect(graphics, rect))
    }
    /// Original `Preload`, PC RVA 0x78860: point-draw upload with the
    /// scene-begun branch. Order-exact: begun path is
    /// [maybe set VF][bind][draw-point]; otherwise
    /// [begin][maybe set VF][bind][draw-point][end]; returns native 0.
    pub fn preload_texture<S: TextureDrawSink>(
        &mut self,
        graphics: TextureGraphics,
        sink: &mut S,
    ) -> Result<(), TextureOperationError<S::Error>> {
        self.available()?;
        if self.textures.call(sink.scene_begun())? {
            if self.textures.call(sink.tl_format())? != VERTEX_FORMAT_TLVERTEX {
                self.textures.call(sink.set_tl_format(TL_FVF))?;
            }
            self.textures.call(sink.bind_raw_graphics(graphics))?;
            self.textures.call(sink.draw_point_up(&[PRELOAD_POINT]))?;
        } else {
            self.textures.call(sink.begin_scene())?;
            if self.textures.call(sink.tl_format())? != VERTEX_FORMAT_TLVERTEX {
                self.textures.call(sink.set_tl_format(TL_FVF))?;
            }
            self.textures.call(sink.bind_raw_graphics(graphics))?;
            self.textures.call(sink.draw_point_up(&[PRELOAD_POINT]))?;
            self.textures.call(sink.end_scene())?;
        }
        Ok(())
    }
    /// Original `Fill`, PC RVA 0x78940: GetDesc, Lock, per-format synthetic
    /// writes over the locked mapping, Unlock, AddDirtyRect, true. Extents
    /// come from `rect` when given (`right-left`/`bottom-top`, ITexture.cpp
    /// :1217-1218), else the desc extents. Stride is the locked pitch: each
    /// row advances by pitch while pixel data advances tightly, so subrect
    /// rows never touch neighboring bytes. L8 ignores pitch (three contiguous
    /// planes). A lock reporting less than one row unlocks and returns
    /// false (native would overrun; the host refuses instead of truncating).
    /// The desc miss and the lock miss both return false (the lock
    /// miss unlocks first, mirroring the fail-path Unlock); unsupported
    /// formats unlock then return false with no dirty.
    pub fn fill_texture<S: TextureSurfaceSink>(
        &mut self,
        graphics: TextureGraphics,
        level: u16,
        rect: Option<Rect>,
        color: u32,
        format: u32,
        sink: &mut S,
    ) -> Result<bool, TextureOperationError<S::Error>> {
        self.available()?;
        let Some(desc) = self.textures.call(sink.surface_desc(graphics, level))? else {
            return Ok(false);
        };
        let Some(surface) = self
            .textures
            .call(sink.get_surface_level(graphics, level))?
        else {
            return Ok(false);
        };
        let Some(mapping) = self.textures.call(sink.lock_surface(surface, rect, 0))? else {
            self.textures.call(sink.unlock_surface(surface))?;
            return Ok(false);
        };
        let (sx, sy) = match rect {
            Some(r) => (
                (r.right - r.left).max(0) as u32,
                (r.bottom - r.top).max(0) as u32,
            ),
            None => (desc.width, desc.height),
        };
        let pitch = mapping.pitch;
        // Short-pitch guard: native would overrun the lock; the host unlocks
        // and reports false instead of truncating row pixels silently.
        // All size math is checked: hostile extents unlock and report
        // instead of wrapping or panicking.
        let total: usize = match format {
            D3DFMT_A8R8G8B8 | D3DFMT_X8R8G8B8 | D3DFMT_R8G8B8 | D3DFMT_R5G6B5 | D3DFMT_X1R5G5B5
            | D3DFMT_A1R5G5B5 | D3DFMT_A4R4G4B4 => {
                let bpp = match format {
                    D3DFMT_R8G8B8 => 3,
                    D3DFMT_R5G6B5 | D3DFMT_X1R5G5B5 | D3DFMT_A1R5G5B5 | D3DFMT_A4R4G4B4 => 2,
                    _ => 4,
                };
                let row = sx.checked_mul(bpp).ok_or(TextureError::HostAllocation)?;
                if pitch < row {
                    self.textures.call(sink.unlock_surface(surface))?;
                    return Ok(false);
                }
                pitch.checked_mul(sy).ok_or(TextureError::HostAllocation)? as usize
            }
            D3DFMT_L8 => sx
                .checked_mul(sy)
                .and_then(|n| n.checked_mul(3))
                .ok_or(TextureError::HostAllocation)? as usize,
            _ => {
                self.textures.call(sink.unlock_surface(surface))?;
                return Ok(false);
            }
        };
        let mut out = Vec::new();
        if out.try_reserve_exact(total).is_err() {
            self.textures.call(sink.unlock_surface(surface))?;
            return Err(TextureError::HostAllocation.into());
        }
        // Per-row emission: pixel bytes advance tightly, the write cursor
        // advances by pitch, so subrect rows stay inside their own rows.
        // Capacity is reserved above, so no further allocation can trap.
        let body: Option<Vec<u8>> = match format {
            D3DFMT_A8R8G8B8 | D3DFMT_X8R8G8B8 => {
                for _ in 0..sy as usize {
                    let base = out.len();
                    for _ in 0..sx as usize {
                        out.extend_from_slice(&color.to_le_bytes());
                    }
                    out.resize(base + pitch as usize, 0);
                }
                Some(out)
            }
            D3DFMT_R8G8B8 => {
                let [_, r, g, b] = color.to_be_bytes();
                for _ in 0..sy as usize {
                    let base = out.len();
                    for _ in 0..sx as usize {
                        out.extend_from_slice(&[r, g, b]);
                    }
                    out.resize(base + pitch as usize, 0);
                }
                Some(out)
            }
            D3DFMT_R5G6B5 | D3DFMT_X1R5G5B5 | D3DFMT_A1R5G5B5 | D3DFMT_A4R4G4B4 => {
                for _ in 0..sy as usize {
                    let base = out.len();
                    for _ in 0..sx as usize {
                        out.extend_from_slice(&(color as u16).to_le_bytes());
                    }
                    out.resize(base + pitch as usize, 0);
                }
                Some(out)
            }
            D3DFMT_L8 => {
                let [_, r, g, b] = color.to_be_bytes();
                for _ in 0..total / 3 {
                    out.extend_from_slice(&[r, g, b]);
                }
                Some(out)
            }
            _ => None,
        };
        let Some(body) = body else {
            self.textures.call(sink.unlock_surface(surface))?;
            return Ok(false);
        };
        self.textures
            .call(sink.write_locked(mapping.mapping, &body))?;
        self.textures.call(sink.unlock_surface(surface))?;
        self.textures.call(sink.add_dirty_rect(graphics, rect))?;
        Ok(true)
    }
    /// Original `Draw(x,y)`, PC RVA 0x78b70: screen-clipped quad blit.
    /// Order: scrn size, intersect (offscreen returns true with no draw),
    /// set texture, clamp U/V, strip draw of 2, on success wrap U/V restore.
    /// A negative draw returns false with no restore.
    pub fn draw_texture_at<S: TextureDrawSink>(
        &mut self,
        key: TextureKey,
        x: i32,
        y: i32,
        width: u32,
        height: u32,
        sink: &mut S,
    ) -> Result<bool, TextureOperationError<S::Error>> {
        self.available()?;
        let rect = Rect {
            left: x,
            top: y,
            right: x + width as i32,
            bottom: y + height as i32,
        };
        self.draw_texture_rect_inner(key, rect, None, sink)
    }
    /// Original `Draw(rect,colors)`, PC RVA 0x78cf0: tinted stretched blit.
    /// Colors publish before positions, both before set_texture; same
    /// clamp/draw/wrap epilogue as `Draw(x,y)`.
    pub fn draw_texture_rect<S: TextureDrawSink>(
        &mut self,
        key: TextureKey,
        rect: Rect,
        colors: [u32; 4],
        sink: &mut S,
    ) -> Result<bool, TextureOperationError<S::Error>> {
        self.available()?;
        self.draw_texture_rect_inner(key, rect, Some(colors), sink)
    }
    fn draw_texture_rect_inner<S: TextureDrawSink>(
        &mut self,
        key: TextureKey,
        rect: Rect,
        colors: Option<[u32; 4]>,
        sink: &mut S,
    ) -> Result<bool, TextureOperationError<S::Error>> {
        let (sx, sy) = self.textures.call(sink.scrn_size())?;
        let screen = Rect {
            left: 0,
            top: 0,
            right: sx,
            bottom: sy,
        };
        let mut vis = Rect {
            left: 0,
            top: 0,
            right: 0,
            bottom: 0,
        };
        if !self
            .textures
            .call(sink.intersect_rect(&mut vis, &rect, &screen))?
        {
            return Ok(true);
        }
        let diffuse = colors.unwrap_or([0xffff_ffff; 4]);
        let quad = [
            TlVertex {
                x: rect.left as f32,
                y: rect.top as f32,
                diffuse: diffuse[0],
                u: 0.0,
                v: 0.0,
            },
            TlVertex {
                x: rect.right as f32,
                y: rect.top as f32,
                diffuse: diffuse[1],
                u: 1.0,
                v: 0.0,
            },
            TlVertex {
                x: rect.left as f32,
                y: rect.bottom as f32,
                diffuse: diffuse[2],
                u: 0.0,
                v: 1.0,
            },
            TlVertex {
                x: rect.right as f32,
                y: rect.bottom as f32,
                diffuse: diffuse[3],
                u: 1.0,
                v: 1.0,
            },
        ];
        self.textures.call(sink.set_texture(key))?;
        self.textures
            .call(sink.set_sampler(0, SAMPLER_U, SAMPLER_CLAMP))?;
        self.textures
            .call(sink.set_sampler(0, SAMPLER_V, SAMPLER_CLAMP))?;
        if self
            .textures
            .call(sink.draw_strip(PRIM_TRIANGLESTRIP, 2, &quad))?
            < 0
        {
            return Ok(false);
        }
        self.textures
            .call(sink.set_sampler(0, SAMPLER_U, SAMPLER_WRAP))?;
        self.textures
            .call(sink.set_sampler(0, SAMPLER_V, SAMPLER_WRAP))?;
        Ok(true)
    }
    pub fn destruct_texture<B: TextureBackend + ?Sized>(
        &mut self,
        k: TextureKey,
        b: &mut B,
    ) -> Result<(), TextureOperationError<<B as BufferBackend>::Error>> {
        self.available()?;
        let t = self.textures.live(k)?;
        if t.references != 1 || t.external_references != 1 {
            return Err(TextureError::ReferenceOwned.into());
        }
        self.textures.destruct(k, &mut self.strings, b)
    }
    pub fn copy_file_name(&mut self, k: TextureKey, alpha: bool) -> Result<CStrKey, TextureError> {
        self.available()?;
        self.textures.domain(k)?;
        let t = self.textures.live(k)?;
        let source = if alpha {
            t.alpha_file_name
        } else {
            t.file_name
        };
        self.external_strings
            .try_reserve(1)
            .map_err(|_| TextureError::HostAllocation)?;
        let key = self.strings.copy_string(source)?;
        self.external_strings.push(key);
        Ok(key)
    }
    pub fn destroy_string<B: TextureBackend + ?Sized>(
        &mut self,
        key: CStrKey,
        b: &mut B,
    ) -> Result<(), TextureOperationError<<B as BufferBackend>::Error>> {
        self.available()?;
        let position = self
            .external_strings
            .iter()
            .position(|x| *x == key)
            .ok_or(TextureError::UnknownExternalString)?;
        string_result(self.strings.destroy_string(key, b))?;
        self.external_strings.swap_remove(position);
        Ok(())
    }
    fn run_objects<T, B: TextureBackend + ?Sized>(
        &mut self,
        b: &mut B,
        op: impl FnOnce(
            &mut ObjectResources,
            &mut Adapter<'_, B>,
        ) -> Result<
            T,
            ObjectOperationError<TextureOperationError<<B as BufferBackend>::Error>>,
        >,
    ) -> Result<T, TextureOperationError<<B as BufferBackend>::Error>> {
        self.available()?;
        // A seeded managed world requires a complete stable backend for object
        // operations, before any ancestor reference/resource effect. This host
        // availability bound also excludes duplicate-record cleanup until direct
        // removals have reduced each target to at most one active record.
        for (i, t) in self.textures.slots.iter().enumerate() {
            if t.as_ref().is_some_and(|t| {
                t.state == TextureState::Live
                    && (t.managed_admitted || t.managed_prepared || t.managed_created)
            }) {
                self.textures.preflight_close(
                    TextureKey {
                        arena: self.textures.identity,
                        slot: i as u32 + 1,
                    },
                    b,
                )?;
            }
        }

        let mut adapter = Adapter {
            textures: &mut self.textures,
            strings: &mut self.strings,
            backend: b,
        };
        op(&mut self.objects, &mut adapter).map_err(|e| match e {
            ObjectOperationError::State(e) => e.into(),
            ObjectOperationError::Backend(e) => {
                self.poisoned = true;
                e
            }
        })
    }
    pub fn set_texture<B: TextureBackend + ?Sized>(
        &mut self,
        material: MaterialKey,
        new: Option<TextureKey>,
        b: &mut B,
    ) -> Result<(), TextureOperationError<<B as BufferBackend>::Error>> {
        self.set_material_texture(material, new, false, b)
    }
    pub fn set_env_texture<B: TextureBackend + ?Sized>(
        &mut self,
        material: MaterialKey,
        new: Option<TextureKey>,
        b: &mut B,
    ) -> Result<(), TextureOperationError<<B as BufferBackend>::Error>> {
        self.set_material_texture(material, new, true, b)
    }
    pub fn set_env_texture_ex<B: TextureBackend + ?Sized>(
        &mut self,
        material: MaterialKey,
        new: Option<TextureKey>,
        blend: u32,
        mode: u32,
        alpha: f32,
        b: &mut B,
    ) -> Result<(), TextureOperationError<<B as BufferBackend>::Error>> {
        self.available()?;
        // Live existence read, mirroring the native this-dereference; the
        // Ex path recomputes flags unconditionally (no token comparison).
        let current_env = self
            .objects
            .managed()
            .resources()
            .material(material)
            .map_err(crate::managed_visual_resources::ManagedError::from)
            .map_err(ObjectError::from)?
            .env_texture;
        let token = new
            .map(|k| {
                self.textures.domain(k)?;
                self.textures.live(k).map(|t| t.token)
            })
            .transpose()?;
        // Same overflow preflight as the non-Ex path: a saturated texture
        // reports a clean TextureError (no poison, no effects) instead of
        // surfacing as a backend failure with partial effects below.
        // Skipped for same-token calls exactly like the non-Ex path, since
        // those perform no refcount traffic (flags/alpha still recompute).
        if token != current_env {
            if let Some(k) = new {
                self.textures.can_retain(k)?;
            }
            if let Some(old) = current_env {
                let key = self.textures.token(old)?;
                self.textures.domain(key)?;
            }
        }
        self.run_objects(b, |o, a| {
            o.set_env_texture_ex(material, token, blend, mode, alpha, a)
        })
    }
    pub fn set_material_ambient(
        &mut self,
        material: MaterialKey,
        color: [f32; 3],
    ) -> Result<(), TextureError> {
        self.available()?;
        self.objects
            .set_material_ambient(material, color)
            .map_err(Into::into)
    }
    pub fn set_material_diffuse(
        &mut self,
        material: MaterialKey,
        color: [f32; 3],
    ) -> Result<(), TextureError> {
        self.available()?;
        self.objects
            .set_material_diffuse(material, color)
            .map_err(Into::into)
    }
    pub fn set_material_emissive(
        &mut self,
        material: MaterialKey,
        color: [f32; 3],
    ) -> Result<(), TextureError> {
        self.available()?;
        self.objects
            .set_material_emissive(material, color)
            .map_err(Into::into)
    }
    pub fn set_material_alpha(
        &mut self,
        material: MaterialKey,
        alpha: f32,
    ) -> Result<(), TextureError> {
        self.available()?;
        self.objects
            .set_material_alpha(material, alpha)
            .map_err(Into::into)
    }
    pub fn set_material_two_sided(&mut self, material: MaterialKey) -> Result<(), TextureError> {
        self.available()?;
        self.objects
            .set_material_two_sided(material)
            .map_err(Into::into)
    }
    pub fn set_material_env_type(
        &mut self,
        material: MaterialKey,
        blend: u32,
    ) -> Result<(), TextureError> {
        self.available()?;
        self.objects
            .set_material_env_type(material, blend)
            .map_err(Into::into)
    }
    pub fn set_material_env_mode(
        &mut self,
        material: MaterialKey,
        mode: u32,
    ) -> Result<(), TextureError> {
        self.available()?;
        self.objects
            .set_material_env_mode(material, mode)
            .map_err(Into::into)
    }
    pub fn set_material_env_scale(
        &mut self,
        material: MaterialKey,
        scale: u32,
    ) -> Result<(), TextureError> {
        self.available()?;
        self.objects
            .set_material_env_scale(material, scale)
            .map_err(Into::into)
    }
    fn set_material_texture<B: TextureBackend + ?Sized>(
        &mut self,
        material: MaterialKey,
        new: Option<TextureKey>,
        env: bool,
        b: &mut B,
    ) -> Result<(), TextureOperationError<<B as BufferBackend>::Error>> {
        self.available()?;
        let current = self
            .objects
            .managed()
            .resources()
            .material(material)
            .map_err(crate::managed_visual_resources::ManagedError::from)
            .map_err(ObjectError::from)?;
        let old = if env {
            current.env_texture
        } else {
            current.texture
        };
        let token = new
            .map(|k| {
                self.textures.domain(k)?;
                self.textures.live(k).map(|t| t.token)
            })
            .transpose()?;
        if token != old {
            if let Some(k) = new {
                self.textures.can_retain(k)?;
            }
            if let Some(old) = old {
                let key = self.textures.token(old)?;
                self.textures.domain(key)?;
            }
        }
        self.run_objects(b, |o, a| {
            if env {
                o.set_env_texture(material, token, a)
            } else {
                o.set_texture(material, token, a)
            }
        })
    }
}
struct Adapter<'a, B: TextureBackend + ?Sized> {
    textures: &'a mut Textures,
    strings: &'a mut CStrings,
    backend: &'a mut B,
}
impl<B: TextureBackend + ?Sized> ManagedVisualBackend for Adapter<'_, B> {
    fn retain_texture(&mut self, t: vr::TextureKey) -> Result<(), Self::Error> {
        let key = self.textures.token(t)?;
        self.textures.retain(key, true).map_err(Into::into)
    }
    fn release_texture(&mut self, t: vr::TextureKey) -> Result<(), Self::Error> {
        let key = self.textures.token(t)?;
        self.textures
            .release(key, true, self.strings, self.backend)
            .map(|_| ())
    }
    fn texture_flags(&mut self, t: vr::TextureKey) -> Result<u32, Self::Error> {
        let key = self.textures.token(t)?;
        Ok(self.textures.live(key)?.flags)
    }
    fn free_raw_vertices(
        &mut self,
        l: MeshLevelKey,
        r: RawVertexBytesKey,
    ) -> Result<(), Self::Error> {
        self.backend
            .free_raw_vertices(l, r)
            .map_err(TextureOperationError::Backend)
    }
}

impl<B: TextureBackend + ?Sized> BufferBackend for Adapter<'_, B> {
    type Error = TextureOperationError<<B as BufferBackend>::Error>;
    fn allocate_buffer(
        &mut self,
        kind: bm::BufferKind,
    ) -> Result<bm::AllocationToken, Self::Error> {
        BufferBackend::allocate_buffer(self.backend, kind).map_err(TextureOperationError::Backend)
    }
    fn free_buffer(&mut self, allocation: bm::AllocationToken) -> Result<(), Self::Error> {
        BufferBackend::free_buffer(self.backend, allocation).map_err(TextureOperationError::Backend)
    }
    fn allocate_block(
        &mut self,
        kind: bm::BufferKind,
        base: u32,
        count: u32,
    ) -> Result<bm::AllocationToken, Self::Error> {
        BufferBackend::allocate_block(self.backend, kind, base, count)
            .map_err(TextureOperationError::Backend)
    }
    fn free_block(&mut self, allocation: bm::AllocationToken) -> Result<(), Self::Error> {
        BufferBackend::free_block(self.backend, allocation).map_err(TextureOperationError::Backend)
    }
    fn create_graphics(
        &mut self,
        request: bm::GraphicsRequest,
    ) -> Result<bm::CreateResult, Self::Error> {
        BufferBackend::create_graphics(self.backend, request)
            .map_err(TextureOperationError::Backend)
    }
    fn discard_managed(&mut self) -> Result<(), Self::Error> {
        BufferBackend::discard_managed(self.backend).map_err(TextureOperationError::Backend)
    }
    fn lock(
        &mut self,
        graphics: bm::GraphicsBuffer,
        flags: u32,
    ) -> Result<bm::LockedDataKey, Self::Error> {
        BufferBackend::lock(self.backend, graphics, flags).map_err(TextureOperationError::Backend)
    }
    fn unlock(&mut self, graphics: bm::GraphicsBuffer) -> Result<(), Self::Error> {
        BufferBackend::unlock(self.backend, graphics).map_err(TextureOperationError::Backend)
    }
    fn release_graphics(&mut self, graphics: bm::GraphicsBuffer) -> Result<(), Self::Error> {
        BufferBackend::release_graphics(self.backend, graphics)
            .map_err(TextureOperationError::Backend)
    }
    fn recompute_vram(&mut self) -> Result<(), Self::Error> {
        BufferBackend::recompute_vram(self.backend).map_err(TextureOperationError::Backend)
    }
    fn warn_unreleased_buffer(&mut self, buffer: bm::BufferKey) -> Result<(), Self::Error> {
        BufferBackend::warn_unreleased_buffer(self.backend, buffer)
            .map_err(TextureOperationError::Backend)
    }
    fn out_of_memory(
        &mut self,
        kind: bm::BufferKind,
        bytes: u32,
        hresult: i32,
    ) -> Result<(), Self::Error> {
        BufferBackend::out_of_memory(self.backend, kind, bytes, hresult)
            .map_err(TextureOperationError::Backend)
    }
    fn driver_present(&self) -> bool {
        self.backend.driver_present()
    }
}
impl TextureResources {
    pub fn create_material(&mut self) -> Result<MaterialKey, TextureError> {
        self.available()?;
        self.objects.create_material().map_err(Into::into)
    }
    pub fn create_face_group(&mut self) -> Result<FaceGroupKey, TextureError> {
        self.available()?;
        self.objects.create_face_group().map_err(Into::into)
    }
    pub fn create_mesh_level(&mut self) -> Result<MeshLevelKey, TextureError> {
        self.available()?;
        self.objects.create_mesh_level().map_err(Into::into)
    }
    pub fn create_mesh_object(&mut self) -> Result<MeshObjectKey, TextureError> {
        self.available()?;
        self.objects.create_mesh_object().map_err(Into::into)
    }
    pub fn create_plain_lod(&mut self) -> Result<PlainLodKey, TextureError> {
        self.available()?;
        self.objects.create_plain_lod().map_err(Into::into)
    }
    pub fn create_object_resources(
        &mut self,
        mesh: Option<MeshObjectKey>,
    ) -> Result<ObjectResourceKey, TextureError> {
        self.available()?;
        self.objects
            .create_object_resources(mesh)
            .map_err(Into::into)
    }
    pub fn retain_material(&mut self, key: MaterialKey) -> Result<(), TextureError> {
        self.available()?;
        self.objects.retain_material(key).map_err(Into::into)
    }
    pub fn retain_mesh_level(&mut self, key: MeshLevelKey) -> Result<(), TextureError> {
        self.available()?;
        self.objects.retain_mesh_level(key).map_err(Into::into)
    }
    pub fn retain_mesh_object(&mut self, key: MeshObjectKey) -> Result<(), TextureError> {
        self.available()?;
        self.objects.retain_mesh_object(key).map_err(Into::into)
    }
    pub fn link_next(
        &mut self,
        head: FaceGroupKey,
        next: FaceGroupKey,
    ) -> Result<(), TextureError> {
        self.available()?;
        self.objects.link_next(head, next).map_err(Into::into)
    }
    pub fn install_mesh_level_bbox(
        &mut self,
        key: MeshLevelKey,
        bbox: [[f32; 3]; 2],
    ) -> Result<(), TextureError> {
        self.available()?;
        self.objects
            .install_mesh_level_bbox(key, bbox)
            .map_err(Into::into)
    }
    pub fn update_mesh_bound_volume(&mut self, key: MeshObjectKey) -> Result<(), TextureError> {
        self.available()?;
        self.objects
            .update_mesh_bound_volume(key)
            .map_err(Into::into)
    }
    pub fn adopt_plain_lod(
        &mut self,
        object: ObjectResourceKey,
        index: u32,
        lod: PlainLodKey,
    ) -> Result<(), TextureError> {
        self.available()?;
        self.objects
            .adopt_plain_lod(object, index, lod)
            .map_err(Into::into)
    }
    pub fn allocate_group_indices<B: TextureBackend + ?Sized>(
        &mut self,
        group: FaceGroupKey,
        num_faces: u32,
        usage: u32,
        backend: &mut B,
    ) -> Result<bool, TextureOperationError<<B as BufferBackend>::Error>> {
        self.run_objects(backend, |o, b| {
            o.allocate_group_indices(group, num_faces, usage, b)
        })
    }
    pub fn allocate_level_vertices<B: TextureBackend + ?Sized>(
        &mut self,
        level: MeshLevelKey,
        num_vertices: u32,
        request: VertexRequest,
        head: Option<FaceGroupKey>,
        backend: &mut B,
    ) -> Result<bool, TextureOperationError<<B as BufferBackend>::Error>> {
        self.run_objects(backend, |o, b| {
            o.allocate_level_vertices(level, num_vertices, request, head, b)
        })
    }
    pub fn allocate_plain_lod_vertices<B: TextureBackend + ?Sized>(
        &mut self,
        lod: PlainLodKey,
        request: VertexRequest,
        backend: &mut B,
    ) -> Result<bool, TextureOperationError<<B as BufferBackend>::Error>> {
        self.run_objects(backend, |o, b| {
            o.allocate_plain_lod_vertices(lod, request, b)
        })
    }
    pub fn release_material<B: TextureBackend + ?Sized>(
        &mut self,
        key: MaterialKey,
        backend: &mut B,
    ) -> Result<u32, TextureOperationError<<B as BufferBackend>::Error>> {
        self.run_objects(backend, |o, b| o.release_material(key, b))
    }
    pub fn release_mesh_level<B: TextureBackend + ?Sized>(
        &mut self,
        key: MeshLevelKey,
        backend: &mut B,
    ) -> Result<u32, TextureOperationError<<B as BufferBackend>::Error>> {
        self.run_objects(backend, |o, b| o.release_mesh_level(key, b))
    }
    pub fn release_mesh_object<B: TextureBackend + ?Sized>(
        &mut self,
        key: MeshObjectKey,
        backend: &mut B,
    ) -> Result<u32, TextureOperationError<<B as BufferBackend>::Error>> {
        self.run_objects(backend, |o, b| o.release_mesh_object(key, b))
    }
    pub fn destroy_face_group<B: TextureBackend + ?Sized>(
        &mut self,
        key: FaceGroupKey,
        backend: &mut B,
    ) -> Result<(), TextureOperationError<<B as BufferBackend>::Error>> {
        self.run_objects(backend, |o, b| o.destroy_face_group(key, b))
    }
    pub fn destroy_plain_lod<B: TextureBackend + ?Sized>(
        &mut self,
        key: PlainLodKey,
        backend: &mut B,
    ) -> Result<(), TextureOperationError<<B as BufferBackend>::Error>> {
        self.run_objects(backend, |o, b| o.destroy_plain_lod(key, b))
    }
    pub fn destruct_plain_lod<B: TextureBackend + ?Sized>(
        &mut self,
        key: PlainLodKey,
        backend: &mut B,
    ) -> Result<(), TextureOperationError<<B as BufferBackend>::Error>> {
        self.run_objects(backend, |o, b| o.destruct_plain_lod(key, b))
    }
    pub fn destroy_object_resources<B: TextureBackend + ?Sized>(
        &mut self,
        key: ObjectResourceKey,
        backend: &mut B,
    ) -> Result<(), TextureOperationError<<B as BufferBackend>::Error>> {
        self.run_objects(backend, |o, b| o.destroy_object_resources(key, b))
    }
    pub fn set_material<B: TextureBackend + ?Sized>(
        &mut self,
        group: FaceGroupKey,
        material: Option<MaterialKey>,
        backend: &mut B,
    ) -> Result<(), TextureOperationError<<B as BufferBackend>::Error>> {
        self.run_objects(backend, |o, b| o.set_material(group, material, b))
    }
    pub fn create_faces<B: TextureBackend + ?Sized>(
        &mut self,
        group: FaceGroupKey,
        num: u32,
        backend: &mut B,
    ) -> Result<(), TextureOperationError<<B as BufferBackend>::Error>> {
        self.run_objects(backend, |o, b| o.create_faces(group, num, b))
    }
    pub fn set_faces<B: TextureBackend + ?Sized>(
        &mut self,
        group: FaceGroupKey,
        faces: Option<&[vr::I3dTriface]>,
        backend: &mut B,
    ) -> Result<(), TextureOperationError<<B as BufferBackend>::Error>> {
        self.run_objects(backend, |o, b| o.set_faces(group, faces, b))
    }
    /// Owned copy of the live locked array (copied while locked from borrowed
    /// state; the pairing flag stays set until `unlock_faces`). The inner layers
    /// keep the borrow; only this outermost façade copies.
    pub fn get_faces<B: TextureBackend + ?Sized>(
        &mut self,
        group: FaceGroupKey,
        backend: &mut B,
    ) -> Result<Option<Vec<vr::I3dTriface>>, TextureOperationError<<B as BufferBackend>::Error>>
    {
        self.run_objects(backend, |o, b| {
            o.get_faces(group, b)
                .map(|faces| faces.map(|faces| faces.to_vec()))
        })
    }
    pub fn unlock_faces<B: TextureBackend + ?Sized>(
        &mut self,
        group: FaceGroupKey,
        backend: &mut B,
    ) -> Result<(), TextureOperationError<<B as BufferBackend>::Error>> {
        self.run_objects(backend, |o, b| o.unlock_faces(group, b))
    }
    pub fn duplicate_face_group<B: TextureBackend + ?Sized>(
        &mut self,
        destination: FaceGroupKey,
        source: FaceGroupKey,
        backend: &mut B,
    ) -> Result<i32, TextureOperationError<<B as BufferBackend>::Error>> {
        self.run_objects(backend, |o, b| {
            o.duplicate_face_group(destination, source, b)
        })
    }
    pub fn detach_face_group_material<B: TextureBackend + ?Sized>(
        &mut self,
        group: FaceGroupKey,
        backend: &mut B,
    ) -> Result<i32, TextureOperationError<<B as BufferBackend>::Error>> {
        self.run_objects(backend, |o, b| o.detach_face_group_material(group, b))
    }
    pub fn set_lod<B: TextureBackend + ?Sized>(
        &mut self,
        mesh: MeshObjectKey,
        level: Option<MeshLevelKey>,
        index: u32,
        backend: &mut B,
    ) -> Result<(), TextureOperationError<<B as BufferBackend>::Error>> {
        self.run_objects(backend, |o, b| o.set_lod(mesh, level, index, b))
    }
    pub fn get_lod(
        &mut self,
        key: MeshObjectKey,
        index: u32,
    ) -> Result<Option<MeshLevelKey>, TextureError> {
        self.available()?;
        self.objects.get_lod(key, index).map_err(Into::into)
    }
    pub fn is_mesh_compatible(
        &mut self,
        first: MeshObjectKey,
        second: MeshObjectKey,
    ) -> Result<bool, TextureError> {
        self.available()?;
        self.objects
            .is_mesh_compatible(first, second)
            .map_err(Into::into)
    }
    pub fn mesh_object_stats(
        &mut self,
        key: MeshObjectKey,
    ) -> Result<crate::visual_resources::I3dMeshStats, TextureError> {
        self.available()?;
        self.objects.mesh_object_stats(key).map_err(Into::into)
    }
    pub fn detach_mesh_materials<B: TextureBackend + ?Sized>(
        &mut self,
        key: MeshObjectKey,
        backend: &mut B,
    ) -> Result<i32, TextureOperationError<<B as BufferBackend>::Error>> {
        self.run_objects(backend, |o, b| o.detach_mesh_materials(key, b))
    }
    pub fn duplicate_mesh_object<B: TextureBackend + ?Sized>(
        &mut self,
        destination: MeshObjectKey,
        source: Option<MeshObjectKey>,
        backend: &mut B,
    ) -> Result<i32, TextureOperationError<<B as BufferBackend>::Error>> {
        self.run_objects(backend, |o, b| {
            o.duplicate_mesh_object(destination, source, b)
        })
    }
    pub fn set_mesh_level_vertices<B: TextureBackend + ?Sized>(
        &mut self,
        level: MeshLevelKey,
        verts: Option<&[u8]>,
        num: u32,
        backend: &mut B,
    ) -> Result<i32, TextureOperationError<<B as BufferBackend>::Error>> {
        self.run_objects(backend, |o, b| {
            o.set_mesh_level_vertices(level, verts, num, b)
        })
    }
    pub fn create_mesh_level_vertices<B: TextureBackend + ?Sized>(
        &mut self,
        level: MeshLevelKey,
        num: u32,
        backend: &mut B,
    ) -> Result<bool, TextureOperationError<<B as BufferBackend>::Error>> {
        self.run_objects(backend, |o, b| o.create_mesh_level_vertices(level, num, b))
    }
    pub fn duplicate_mesh_level<B: TextureBackend + ?Sized>(
        &mut self,
        destination: MeshLevelKey,
        source: Option<MeshLevelKey>,
        backend: &mut B,
    ) -> Result<i32, TextureOperationError<<B as BufferBackend>::Error>> {
        self.run_objects(backend, |o, b| {
            o.duplicate_mesh_level(destination, source, b)
        })
    }
    pub fn reclaim_unused_indices<B: TextureBackend + ?Sized>(
        &mut self,
        backend: &mut B,
    ) -> Result<(), TextureOperationError<<B as BufferBackend>::Error>> {
        self.run_objects(backend, |o, b| o.reclaim_unused_indices(b))
    }
    pub fn reclaim_unused_vertices<B: TextureBackend + ?Sized>(
        &mut self,
        backend: &mut B,
    ) -> Result<(), TextureOperationError<<B as BufferBackend>::Error>> {
        self.run_objects(backend, |o, b| o.reclaim_unused_vertices(b))
    }
    pub fn unlock_all_indices<B: TextureBackend + ?Sized>(
        &mut self,
        backend: &mut B,
    ) -> Result<(), TextureOperationError<<B as BufferBackend>::Error>> {
        self.run_objects(backend, |o, b| o.unlock_all_indices(b))
    }
    pub fn unlock_all_vertices<B: TextureBackend + ?Sized>(
        &mut self,
        backend: &mut B,
    ) -> Result<(), TextureOperationError<<B as BufferBackend>::Error>> {
        self.run_objects(backend, |o, b| o.unlock_all_vertices(b))
    }
}

#[cfg(test)]
#[path = "itexture_inline_tests.rs"]
mod tests;
