//! Owned plain-material, face-group, mesh-level and mesh-object lifecycles.
//!
//! Original LS3DF SHA-256 e211c85009440d6c032f2074d79184f074a9a046574648745c2594b4cef178a6:
//! material constructor/Release/SetTexture/SetEnvTexture RVAs 0x2ade0/0x2aef0/
//! 0x2af90/0x2b000; face-group constructor/SetMaterial/deleting destructor
//! 0x30560/0x30580/0x30960; mesh-level constructor/Release 0x30900/0x309b0.
//! Names have original PS2 symbol provenance. This owns reference relationships,
//! not native pointers or GPU managers. Texture references and buffer-block
//! destruction require a concrete backend; there is no implicit no-op backend.
//! Mesh-object constructor/Release/SetLOD/UpdateBoundVolume use RVAs
//! 0x31320/0x313a0/0x31550/0x31400. Animated material playback follows pinned
//! mafia-re eb5a921 I3d_material.cpp; native runtime parity remains unverified.
//! The mesh constructor constant uses the verified PC24 round-to-nearest context;
//! alternate original floating-control modes are not represented.
//!
//! Keys are arena-scoped and never reused. Accepted counts stay within positive
//! signed i32; native negative/wrapped counts are not admitted. Intake helpers
//! transfer unique buffer/chain ownership and are host adapters, not reconstructed
//! loading or AddFGroup methods. A backend failure preserves completed effects
//! and poisons mutation: failed calls may have effects and cannot be replayed.
//! Read-only access remains available for inspecting that interrupted prefix.
//! Resources require explicit release with their backend; Drop cannot perform it.

use crate::mesh_bounds::{update_mesh_bounds, MeshBoundVolume, MeshBoundsError};
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT_ARENA: AtomicU64 = AtomicU64::new(1);

macro_rules! resource_key {
    ($name:ident) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub struct $name {
            arena: u64,
            slot: u32,
        }
        impl $name {
            pub fn arena(self) -> u64 {
                self.arena
            }
            pub fn slot(self) -> u32 {
                self.slot
            }
        }
    };
}
resource_key!(MaterialKey);
resource_key!(FaceGroupKey);
resource_key!(MeshLevelKey);
resource_key!(MeshObjectKey);
impl MeshObjectKey {
    /// Unowned identity for tests that only observe handle ordering.
    pub fn synthetic(arena: u64, slot: u32) -> Self {
        Self { arena, slot }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TextureKey(pub u64);
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct IndexBufferKey(pub u64);
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct IndexBufferHandle(pub u64);
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct VertexBufferKey(pub u64);
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct VertexBufferHandle(pub u64);
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RawVertexBytesKey(pub u64);

/// COMPLETE_IB_STRUCT projection: the manager owns a block at buffer/base;
/// the graphics handle names its shared allocation, not another owned reference.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CompleteIndexBuffer {
    pub buffer: Option<IndexBufferKey>,
    pub base: u32,
    pub graphics: Option<IndexBufferHandle>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VertexBufferPointer {
    Managed(VertexBufferKey),
    RawBytes(RawVertexBytesKey),
}
/// COMPLETE_VB_STRUCT projection. A zero-vertex nonnull buffer denotes raw
/// bytes in the original destructor, so that ownership is typed explicitly.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CompleteVertexBuffer {
    pub buffer: Option<VertexBufferPointer>,
    pub base: u32,
    pub graphics: Option<VertexBufferHandle>,
}

/// Every operation on one arena must use the same compatible external identity
/// domain and ownership backend; an unrelated backend cannot reuse numeric IDs.
/// Descriptor intake transfers exclusive ownership across *all* arenas sharing
/// that backend. Per-arena alias checks cannot establish cross-arena exclusivity.
/// IDs identify live external resources over this backend's lifetime. Texture
/// retain/release own one reference per material slot, including aliased slots.
/// Manager callbacks free one buffer/base block, never the entire shared graphics
/// handle. They receive null descriptors too, matching the original call boundary.
/// An error may have effects: the arena stops and never retries any operation.
/// Callbacks must not synchronously mutate this resource arena.
pub trait VisualResourceBackend {
    type Error;
    fn retain_texture(&mut self, texture: TextureKey) -> Result<(), Self::Error>;
    fn release_texture(&mut self, texture: TextureKey) -> Result<(), Self::Error>;
    fn texture_flags(&mut self, texture: TextureKey) -> Result<u32, Self::Error>;
    fn free_index_block(
        &mut self,
        owner: FaceGroupKey,
        block: CompleteIndexBuffer,
    ) -> Result<(), Self::Error>;
    fn free_vertex_block(
        &mut self,
        owner: MeshLevelKey,
        block: CompleteVertexBuffer,
    ) -> Result<(), Self::Error>;
    fn free_raw_vertices(
        &mut self,
        owner: MeshLevelKey,
        bytes: RawVertexBytesKey,
    ) -> Result<(), Self::Error>;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ResourceKey {
    Material(MaterialKey),
    FaceGroup(FaceGroupKey),
    MeshLevel(MeshLevelKey),
    MeshObject(MeshObjectKey),
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FaceGroupOwner {
    Next(FaceGroupKey),
    MeshLevel(MeshLevelKey),
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VisualResourceError {
    IdentityOverflow,
    HostAllocation,
    ForeignArena,
    UnknownMaterial(MaterialKey),
    UnknownFaceGroup(FaceGroupKey),
    UnknownMeshLevel(MeshLevelKey),
    UnknownMeshObject(MeshObjectKey),
    MeshLevelReferenceOwned(MeshLevelKey),
    InvalidLodIndex(u32),
    UnsupportedLodIndex(u32),
    MeshBounds(MeshBoundsError),
    ReferenceOverflow(ResourceKey),
    MaterialReferenceOwned(MaterialKey),
    FaceGroupOwned(FaceGroupKey),
    InvalidFaceGroupChain,
    StorageAlreadyInstalled,
    AnimatedMaterialRequiresDerivedCopy,
    UnsupportedMaterialAnimation(&'static str),
    InvalidVertexStorage,
    InvalidExternalIdentity,
    BufferBlockAlreadyOwned,
    Poisoned,
}
#[derive(Debug, PartialEq, Eq)]
pub enum VisualResourceOperationError<E> {
    Resource(VisualResourceError),
    Backend(E),
}
impl<E> From<VisualResourceError> for VisualResourceOperationError<E> {
    fn from(value: VisualResourceError) -> Self {
        Self::Resource(value)
    }
}

#[derive(Debug, PartialEq)]
pub struct I3dMaterial {
    pub references: u32,
    pub flags: u32,
    pub texture: Option<TextureKey>,
    pub env_texture: Option<TextureKey>,
    pub ambient: [f32; 3],
    pub diffuse: [f32; 3],
    pub emissive: [f32; 3],
    pub alpha: f32,
    pub env_alpha: f32,
    /// Derived animated-material owner. The current texture fields above are
    /// borrowed aliases into these vectors and never add another reference.
    pub animation: Option<AnimatedMaterialFrames>,
    external_references: u32,
}
/// Owned I3D_anim_material frame arrays and independent lazy playback clocks.
/// Current texture aliases never own an additional reference.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AnimatedMaterialFrames {
    pub textures: Vec<Option<TextureKey>>,
    pub env_textures: Vec<Option<TextureKey>>,
    pub frame: usize,
    pub env_frame: usize,
    pub loop_frame: i32,
    pub frame_delay: i32,
    pub env_loop_frame: i32,
    pub env_frame_delay: i32,
    pub elapsed: i32,
    pub last_time: i32,
    pub env_elapsed: i32,
    pub env_last_time: i32,
    configured: bool,
}
impl AnimatedMaterialFrames {
    fn constructor(time: i32) -> Self {
        Self {
            textures: vec![None],
            env_textures: vec![None],
            frame: 0,
            env_frame: 0,
            loop_frame: 0,
            frame_delay: 0,
            env_loop_frame: 0,
            env_frame_delay: 0,
            elapsed: 0,
            last_time: time,
            env_elapsed: 0,
            env_last_time: time,
            configured: false,
        }
    }
}
/// Host guard failures describe boundaries outside the admitted safe source
/// domain. They are not original LS3D_RESULT values or native success claims.
// Keep the two independent channels' actual fields borrowed separately; a
// copied channel state would obscure the reached source mutation prefix.
#[allow(clippy::too_many_arguments)]
fn update_material_channel(
    textures: &[Option<TextureKey>],
    frame: &mut usize,
    elapsed: &mut i32,
    last_time: &mut i32,
    delay: i32,
    loop_frame: i32,
    texture: &mut Option<TextureKey>,
    time: i32,
    random: &mut lhr_math_native::light_crt_random::LightCrtRandom,
) -> Result<(), VisualResourceError> {
    use VisualResourceError::UnsupportedMaterialAnimation as Unsupported;
    if textures.is_empty() {
        return Err(Unsupported("empty frame array access"));
    }
    // Symmetry with set_material_current_frame: len as i32 casts below need
    // the bound (2-billion-texture vectors are unreachable in practice).
    if textures.len() > i32::MAX as usize {
        return Err(Unsupported("frame selection array length"));
    }
    if textures.len() < 2 || delay == 0 {
        *texture = textures[0];
        return Ok(());
    }
    if *last_time == 0 {
        *texture = *textures
            .get(*frame)
            .ok_or(Unsupported("current frame access"))?;
        *last_time = time;
        *elapsed = 0;
        return Ok(());
    }
    if *last_time != time {
        // PC integer arithmetic wraps at 32 bits; no wall-clock saturation.
        let delta = time.wrapping_sub(*last_time);
        if loop_frame == -1 {
            if delta < delay {
                return Ok(());
            }
            if delay < 0 {
                return Err(Unsupported("negative random frame delay"));
            }
            *frame = random.next_value() as usize % textures.len();
        } else {
            *elapsed = elapsed.wrapping_add(delta);
            if *elapsed >= delay {
                if delay < 0 {
                    return Err(Unsupported("negative sequential frame delay"));
                }
                // Count source while-loop iterations arithmetically. At the
                // wrap the source uses frame % (len-loop), not (frame-loop) %
                // (len-loop). Its nonzero-loop cycle can therefore start later
                // than loop_frame. No RNG calls or intermediate callbacks occur.
                let steps = (*elapsed / delay) as usize;
                if *frame >= textures.len() {
                    return Err(Unsupported("current frame before sequential increment"));
                }
                let until_wrap = textures.len() - *frame;
                if steps < until_wrap {
                    *elapsed %= delay;
                    *frame += steps;
                } else {
                    // Preserve the reached subtraction/increment prefix when
                    // the original would divide by zero or index outside its
                    // admitted frame domain on the first wrap.
                    *elapsed = elapsed.wrapping_sub((until_wrap as i32).wrapping_mul(delay));
                    *frame = textures.len();
                    if loop_frame < 0 || loop_frame as usize >= textures.len() {
                        return Err(Unsupported("sequential loop frame at wrap"));
                    }
                    let loop_frame = loop_frame as usize;
                    let start = loop_frame + *frame % (textures.len() - loop_frame);
                    *frame = start + (steps - until_wrap) % (textures.len() - start);
                    *elapsed %= delay;
                }
            }
        }
        *last_time = time;
    }
    *texture = *textures
        .get(*frame)
        .ok_or(Unsupported("current frame access"))?;
    Ok(())
}

impl VisualResources {
    /// Publish the host's driver timeline without advancing any material.
    pub fn set_material_driver_time(&mut self, time: i32) -> Result<(), VisualResourceError> {
        self.available()?;
        self.material_driver_time = time;
        Ok(())
    }
    pub fn material_driver_time(&self) -> i32 {
        self.material_driver_time
    }
    /// I3D_material::GetTexture: UpdateTexture is reached only for animated
    /// flags, and only this channel consumes elapsed time or CRT random values.
    pub fn get_material_texture(
        &mut self,
        key: MaterialKey,
        random: &mut lhr_math_native::light_crt_random::LightCrtRandom,
    ) -> Result<Option<TextureKey>, VisualResourceError> {
        self.material_texture_access(key, false, random)
    }
    pub fn get_material_env_texture(
        &mut self,
        key: MaterialKey,
        random: &mut lhr_math_native::light_crt_random::LightCrtRandom,
    ) -> Result<Option<TextureKey>, VisualResourceError> {
        self.material_texture_access(key, true, random)
    }
    fn material_texture_access(
        &mut self,
        key: MaterialKey,
        environment: bool,
        random: &mut lhr_math_native::light_crt_random::LightCrtRandom,
    ) -> Result<Option<TextureKey>, VisualResourceError> {
        self.available()?;
        let time = self.material_driver_time;
        let material = self.material_mut(key)?;
        if material.flags & 0x0400_0000 != 0 {
            let frames = material.animation.as_mut().ok_or(
                VisualResourceError::UnsupportedMaterialAnimation(
                    "animated flag without derived owner",
                ),
            )?;
            if environment {
                update_material_channel(
                    &frames.env_textures,
                    &mut frames.env_frame,
                    &mut frames.env_elapsed,
                    &mut frames.env_last_time,
                    frames.env_frame_delay,
                    frames.env_loop_frame,
                    &mut material.env_texture,
                    time,
                    random,
                )?;
            } else {
                update_material_channel(
                    &frames.textures,
                    &mut frames.frame,
                    &mut frames.elapsed,
                    &mut frames.last_time,
                    frames.frame_delay,
                    frames.loop_frame,
                    &mut material.texture,
                    time,
                    random,
                )?;
            }
        }
        Ok(if environment {
            material.env_texture
        } else {
            material.texture
        })
    }
    /// Source SetCurrentFrame wraps nonnegative color indices, whereas the
    /// environment setter rejects indices strictly greater than its length.
    /// The source's accepted f==env_len would index outside its vector; expose
    /// that reached boundary as unsupported after its timing/frame writes.
    pub fn set_material_current_frame(
        &mut self,
        key: MaterialKey,
        mut frame: i32,
        environment: bool,
    ) -> Result<bool, VisualResourceError> {
        self.available()?;
        let time = self.material_driver_time;
        let material = self.material_mut(key)?;
        let frames = material
            .animation
            .as_mut()
            .ok_or(VisualResourceError::AnimatedMaterialRequiresDerivedCopy)?;
        let (textures, current, last_time, alias) = if environment {
            (
                &frames.env_textures,
                &mut frames.env_frame,
                &mut frames.env_last_time,
                &mut material.env_texture,
            )
        } else {
            (
                &frames.textures,
                &mut frames.frame,
                &mut frames.last_time,
                &mut material.texture,
            )
        };
        if environment && (textures.is_empty() || i64::from(frame) > textures.len() as i64) {
            return Ok(false);
        }
        if textures.is_empty() || textures.len() > i32::MAX as usize {
            return Err(VisualResourceError::UnsupportedMaterialAnimation(
                "frame selection array length",
            ));
        }
        if !environment && frame >= textures.len() as i32 {
            frame %= textures.len() as i32;
        }
        if frame >= 0 {
            *current = frame as usize;
            *last_time = 0;
        } else {
            *last_time = time;
            *current = 0;
        }
        *alias =
            *textures
                .get(*current)
                .ok_or(VisualResourceError::UnsupportedMaterialAnimation(
                    "environment frame equals array length",
                ))?;
        Ok(true)
    }
}

impl I3dMaterial {
    pub fn external_references(&self) -> u32 {
        self.external_references
    }
}
/// Upstream working name for the 3-index face record (`I3D_triface` in mafia-re
/// I3d_mesh.cpp), not an evidenced original symbol. Three little-endian u16
/// indices (6 bytes): evidenced by the native num*3 manager count (CreateFaces
/// 0x30610 `LEA EDX,[ESI+ESI*2]`) with num*6 memcpy bytes (SetFaces 0x305b0,
/// Duplicate 0x30800) and the base*2 byte offset in the GetFaces 0x30690 return
/// (`LEA EAX,[EDX+EBX*2]`).
pub type I3dTriface = [u16; 3];
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct I3dFaceGroup {
    pub material: Option<MaterialKey>,
    pub num_faces: u32,
    pub next: Option<FaceGroupKey>,
    pub index_buffer: CompleteIndexBuffer,
    pub owner: Option<FaceGroupOwner>,
    /// CPU triface array owned by the SetFaces/CreateFaces/Duplicate family
    /// (RVAs 0x305b0/0x30610/0x30800). Manager-intake storage
    /// (`install_index_block`) carries no CPU bytes; mixing contracts is a
    /// disclosed host boundary (see `get_faces`).
    pub faces: Vec<I3dTriface>,
    /// Host lock pairing for GetFaces/UnlockFaces (RVAs 0x30690/0x30780).
    /// Native lock traffic lives in the manager's buffer Lock/Unlock; this
    /// flag only records that the CPU array was served and awaits release.
    pub faces_locked: bool,
}
#[derive(Debug, PartialEq)]
pub struct I3dMeshLevel {
    pub references: u32,
    pub num_vertices: u32,
    pub vertex_buffer: CompleteVertexBuffer,
    pub num_fgroups: u32,
    pub fgroups: Option<FaceGroupKey>,
    pub bbox: [[f32; 3]; 2],
    pub lod_dist: f32,
    pub mesh_flags: u32,
    pub env_scale: f32,
    storage_installed: bool,
    external_references: u32,
    orphaned_references: u32,
}
impl I3dMeshLevel {
    pub fn external_references(&self) -> u32 {
        self.external_references
    }
    /// Native references stranded when a mesh object retires with nonnull
    /// slots above its truncated num_lods. They are never implicitly released.
    pub fn orphaned_references(&self) -> u32 {
        self.orphaned_references
    }
}

#[derive(Debug, PartialEq)]
pub struct I3dMeshObject {
    pub references: u32,
    pub num_lods: u32,
    pub levels: [Option<MeshLevelKey>; 10],
    /// Raw state for diagnosing native-order prefixes. Use bound_volume() to
    /// require an available complete result rather than an interrupted sphere.
    pub bounds: MeshBoundVolume,
    pub u_ofs: f32,
    pub v_ofs: f32,
    pub env_u_ofs: f32,
    pub env_v_ofs: f32,
    bounds_available: bool,
}
impl I3dMeshObject {
    pub fn bound_volume(&self) -> Option<&MeshBoundVolume> {
        (self.references != 0 && self.bounds_available).then_some(&self.bounds)
    }
}

#[derive(Debug)]
pub struct VisualResources {
    identity: u64,
    material_driver_time: i32,
    materials: Vec<Option<I3dMaterial>>,
    face_groups: Vec<Option<I3dFaceGroup>>,
    mesh_levels: Vec<Option<I3dMeshLevel>>,
    mesh_objects: Vec<Option<I3dMeshObject>>,
    poisoned: bool,
}
impl VisualResources {
    pub fn new() -> Result<Self, VisualResourceError> {
        let identity = NEXT_ARENA
            .try_update(Ordering::Relaxed, Ordering::Relaxed, |n| n.checked_add(1))
            .map_err(|_| VisualResourceError::IdentityOverflow)?;
        Ok(Self {
            identity,
            material_driver_time: 0,
            materials: Vec::new(),
            face_groups: Vec::new(),
            mesh_levels: Vec::new(),
            mesh_objects: Vec::new(),
            poisoned: false,
        })
    }
    pub fn identity(&self) -> u64 {
        self.identity
    }
    pub fn is_poisoned(&self) -> bool {
        self.poisoned
    }
    fn available(&self) -> Result<(), VisualResourceError> {
        if self.poisoned {
            Err(VisualResourceError::Poisoned)
        } else {
            Ok(())
        }
    }
    fn slot(&self, arena: u64, slot: u32) -> Result<usize, VisualResourceError> {
        if arena != self.identity {
            return Err(VisualResourceError::ForeignArena);
        }
        Ok(slot
            .checked_sub(1)
            .ok_or(VisualResourceError::IdentityOverflow)? as usize)
    }
    pub fn material(&self, key: MaterialKey) -> Result<&I3dMaterial, VisualResourceError> {
        self.materials
            .get(self.slot(key.arena, key.slot)?)
            .and_then(Option::as_ref)
            .ok_or(VisualResourceError::UnknownMaterial(key))
    }
    /// Borrow actual material state for host diagnostics, including an
    /// interrupted owner. Inspection never invokes the lazy texture getters,
    /// advances either clock, consumes random values, or retains textures.
    pub fn materials(&self) -> impl Iterator<Item = (MaterialKey, &I3dMaterial)> {
        self.materials
            .iter()
            .enumerate()
            .filter_map(|(index, value)| {
                value.as_ref().map(|material| {
                    (
                        MaterialKey {
                            arena: self.identity,
                            slot: index as u32 + 1,
                        },
                        material,
                    )
                })
            })
    }
    pub fn face_group(&self, key: FaceGroupKey) -> Result<&I3dFaceGroup, VisualResourceError> {
        self.face_groups
            .get(self.slot(key.arena, key.slot)?)
            .and_then(Option::as_ref)
            .ok_or(VisualResourceError::UnknownFaceGroup(key))
    }
    pub fn mesh_level(&self, key: MeshLevelKey) -> Result<&I3dMeshLevel, VisualResourceError> {
        self.mesh_levels
            .get(self.slot(key.arena, key.slot)?)
            .and_then(Option::as_ref)
            .ok_or(VisualResourceError::UnknownMeshLevel(key))
    }
    pub fn mesh_object(&self, key: MeshObjectKey) -> Result<&I3dMeshObject, VisualResourceError> {
        self.mesh_objects
            .get(self.slot(key.arena, key.slot)?)
            .and_then(Option::as_ref)
            .ok_or(VisualResourceError::UnknownMeshObject(key))
    }
    fn material_mut(&mut self, key: MaterialKey) -> Result<&mut I3dMaterial, VisualResourceError> {
        let i = self.slot(key.arena, key.slot)?;
        self.materials
            .get_mut(i)
            .and_then(Option::as_mut)
            .ok_or(VisualResourceError::UnknownMaterial(key))
    }
    fn face_group_mut(
        &mut self,
        key: FaceGroupKey,
    ) -> Result<&mut I3dFaceGroup, VisualResourceError> {
        let i = self.slot(key.arena, key.slot)?;
        self.face_groups
            .get_mut(i)
            .and_then(Option::as_mut)
            .ok_or(VisualResourceError::UnknownFaceGroup(key))
    }
    fn mesh_level_mut(
        &mut self,
        key: MeshLevelKey,
    ) -> Result<&mut I3dMeshLevel, VisualResourceError> {
        let i = self.slot(key.arena, key.slot)?;
        self.mesh_levels
            .get_mut(i)
            .and_then(Option::as_mut)
            .ok_or(VisualResourceError::UnknownMeshLevel(key))
    }
    fn mesh_object_mut(
        &mut self,
        key: MeshObjectKey,
    ) -> Result<&mut I3dMeshObject, VisualResourceError> {
        let i = self.slot(key.arena, key.slot)?;
        self.mesh_objects
            .get_mut(i)
            .and_then(Option::as_mut)
            .ok_or(VisualResourceError::UnknownMeshObject(key))
    }
    fn push<T>(slots: &mut Vec<Option<T>>, value: T) -> Result<u32, VisualResourceError> {
        let key = u32::try_from(slots.len())
            .ok()
            .and_then(|n| n.checked_add(1))
            .ok_or(VisualResourceError::IdentityOverflow)?;
        slots
            .try_reserve(1)
            .map_err(|_| VisualResourceError::HostAllocation)?;
        slots.push(Some(value));
        Ok(key)
    }
    /// Driver factory 0x19090 `I3D_driver::CreateMaterial` (mafia-re
    /// `ls3df/I3D/I3d_driver.cpp:1364`): operator-new owner is the caller;
    /// a null return reaches `ErrorHandler(I3DERR_OUTOFMEM, ERR_FATAL)`
    /// (disclosed diagnostic, no native handler at runtime). The inlined
    /// material ctor words below are the already-overlayed callee.
    pub fn create_material(&mut self) -> Result<MaterialKey, VisualResourceError> {
        self.available()?;
        let slot = Self::push(
            &mut self.materials,
            I3dMaterial {
                references: 1,
                external_references: 1,
                flags: 1,
                texture: None,
                env_texture: None,
                ambient: [1.; 3],
                diffuse: [1.; 3],
                emissive: [0.; 3],
                alpha: 1.,
                env_alpha: 1.,
                animation: None,
            },
        )?;
        Ok(MaterialKey {
            arena: self.identity,
            slot,
        })
    }
    /// Driver factory 0x19100 `I3D_driver::CreateAnimMaterial` (mafia-re
    /// `ls3df/I3D/I3d_driver.cpp:1374`): operator-new owner is the caller;
    /// a null return reaches `ErrorHandler(I3DERR_OUTOFMEM, ERR_FATAL)`
    /// (disclosed diagnostic, no native handler at runtime). The derived
    /// constructor below owns one null entry in each frame array.
    pub fn create_animated_material(&mut self) -> Result<MaterialKey, VisualResourceError> {
        let key = self.create_material()?;
        let time = self.material_driver_time;
        let material = self.material_mut(key)?;
        material.flags |= 0x0400_0000;
        material.animation = Some(AnimatedMaterialFrames::constructor(time));
        Ok(key)
    }
    /// Driver factory 0x191a0 `I3D_driver::CreateFaceGroup` (mafia-re
    /// `ls3df/I3D/I3d_driver.cpp:1391`): operator-new owner is the caller
    /// (no null check in the factory body; the ctor-callee linkage is
    /// already overlayed).
    pub fn create_face_group(&mut self) -> Result<FaceGroupKey, VisualResourceError> {
        self.available()?;
        let slot = Self::push(
            &mut self.face_groups,
            I3dFaceGroup {
                material: None,
                num_faces: 0,
                next: None,
                index_buffer: CompleteIndexBuffer::default(),
                owner: None,
                faces: Vec::new(),
                faces_locked: false,
            },
        )?;
        Ok(FaceGroupKey {
            arena: self.identity,
            slot,
        })
    }
    /// Working name for the direct `material` member read on `I3D_face_group`
    /// (mafia-re ls3df/I3D/I3D.h carries the group material as a public
    /// member). The original reads it with no accessor, so no LS3DF FUNCTION
    /// address exists and none is claimed. A detached group reads as `None`,
    /// matching the native null member.
    pub fn face_group_material(
        &self,
        group: FaceGroupKey,
    ) -> Result<Option<MaterialKey>, VisualResourceError> {
        Ok(self.face_group(group)?.material)
    }
    /// Working name for the direct `num_faces` member read on
    /// `I3D_face_group` (mafia-re ls3df/I3D/I3D.h carries it as a public
    /// member, read by the game's inline `NumFaces`). The original reads it
    /// with no standalone LS3DF accessor, so no LS3DF FUNCTION address
    /// exists and none is claimed. Reports the stored triangle count.
    pub fn face_group_num_faces(&self, group: FaceGroupKey) -> Result<u32, VisualResourceError> {
        Ok(self.face_group(group)?.num_faces)
    }
    /// Working name for the direct `next` member read on `I3D_face_group`
    /// (mafia-re ls3df/I3D/I3D.h carries it as a public member, read by the
    /// game's inline `GetNext`). Same inline-only status as
    /// `face_group_num_faces`: no LS3DF FUNCTION address exists and none is
    /// claimed. Reports the level-local successor link, if any.
    pub fn face_group_next(
        &self,
        group: FaceGroupKey,
    ) -> Result<Option<FaceGroupKey>, VisualResourceError> {
        Ok(self.face_group(group)?.next)
    }
    /// Working name for the direct `mesh_flags` member read on
    /// `I3D_mesh_level` (mafia-re ls3df/I3D/I3D.h:4120-4123, the game's
    /// inline `GetFlags` returns it by reference). The original reads it
    /// with no standalone LS3DF accessor, so no LS3DF FUNCTION address
    /// exists and none is claimed. Reports the stored level flag word.
    pub fn mesh_level_flags_of(&self, level: MeshLevelKey) -> Result<u32, VisualResourceError> {
        Ok(self.mesh_level(level)?.mesh_flags)
    }
    /// Working name for the direct `num_lods` member read on
    /// `I3D_mesh_object` (mafia-re ls3df/I3D/I3D.h:5061-5064, the game's
    /// inline `NumLODs` returns it by reference). Same inline-only status
    /// as `mesh_level_flags_of`: no LS3DF FUNCTION address exists and none
    /// is claimed. Reports the stored level count (slots above it keep
    /// their residue and are never implicitly released).
    pub fn mesh_object_lod_count(&self, mesh: MeshObjectKey) -> Result<u32, VisualResourceError> {
        Ok(self.mesh_object(mesh)?.num_lods)
    }
    /// Working name for the direct `num_fgroups` member read on
    /// `I3D_mesh_level` (mafia-re ls3df/I3D/I3D.h:5055-5058, the game's
    /// inline `NumFGroups` returns it by reference). Same inline-only
    /// status as `mesh_level_flags_of`: no LS3DF FUNCTION address exists
    /// and none is claimed. Reports the stored face-group count.
    pub fn mesh_level_group_count(&self, level: MeshLevelKey) -> Result<u32, VisualResourceError> {
        Ok(self.mesh_level(level)?.num_fgroups)
    }
    /// Driver factory 0x19200 `I3D_driver::CreateMeshLevel` (mafia-re
    /// `ls3df/I3D/I3d_driver.cpp:1398`): operator-new owner is the caller
    /// (no null check in the factory body; the ctor-callee linkage is
    /// already overlayed).
    pub fn create_mesh_level(&mut self) -> Result<MeshLevelKey, VisualResourceError> {
        self.available()?;
        let slot = Self::push(
            &mut self.mesh_levels,
            I3dMeshLevel {
                references: 1,
                num_vertices: 0,
                vertex_buffer: CompleteVertexBuffer::default(),
                num_fgroups: 0,
                fgroups: None,
                bbox: [
                    [f32::from_bits(0x5a0e1bca); 3],
                    [f32::from_bits(0xda0e1bca); 3],
                ],
                lod_dist: 0.,
                mesh_flags: 0,
                env_scale: f32::from_bits(0x403504f3),
                storage_installed: false,
                external_references: 1,
                orphaned_references: 0,
            },
        )?;
        Ok(MeshLevelKey {
            arena: self.identity,
            slot,
        })
    }
    /// Driver factory 0x19260 `I3D_driver::CreateMesh` (mafia-re
    /// `ls3df/I3D/I3d_driver.cpp:1405`, evidenced PS2 original name):
    /// operator-new owner is the caller (no null check in the factory
    /// body; the ctor-callee linkage is already overlayed).
    pub fn create_mesh_object(&mut self) -> Result<MeshObjectKey, VisualResourceError> {
        self.available()?;
        let slot = Self::push(
            &mut self.mesh_objects,
            I3dMeshObject {
                references: 1,
                num_lods: 0,
                levels: [None; 10],
                bounds: MeshBoundVolume::CONSTRUCTOR,
                u_ofs: 0.,
                v_ofs: 0.,
                env_u_ofs: 0.,
                env_v_ofs: 0.,
                bounds_available: true,
            },
        )?;
        Ok(MeshObjectKey {
            arena: self.identity,
            slot,
        })
    }
    /// Host intake of a known level box, independent of vertex allocation.
    /// Raw bits are retained; UpdateBoundVolume supplies the original X-validity
    /// tests and arithmetic admission. Existing object volumes stay cached.
    pub fn install_mesh_level_bbox(
        &mut self,
        key: MeshLevelKey,
        bbox: [[f32; 3]; 2],
    ) -> Result<(), VisualResourceError> {
        self.available()?;
        self.mesh_level_mut(key)?.bbox = bbox;
        Ok(())
    }
    /// UpdateBBox30a50 Invalidate words: empty lock yields these exact bits.
    /// Same words as the mesh-level constructor (single definition point for
    /// the shared constant; both sites spell the identical words).
    pub(crate) const INVALID_MESH_BOUNDS: [[f32; 3]; 2] = [
        [f32::from_bits(0x5a0e1bca); 3],
        [f32::from_bits(0xda0e1bca); 3],
    ];
    /// LS3DF.dll SHA-256 e211c85009440d6c032f2074d79184f074a9a046574648745c2594b4cef178a6,
    /// RVA 0x30a50. Upstream working name I3D_mesh_level::UpdateBBox
    /// (mafia-re I3d_mesh.cpp:165-178), not an evidenced original symbol.
    /// Precision policy: explicit ordered `<`/`>` per axis, never f32::min/max
    /// (those prefer numbers over NaN; the original keeps a NaN seed and
    /// ignores later NaNs because unordered comparisons are false). No FTZ,
    /// no rounding-mode dependence: only moves and ordered compares.
    /// Reads raw vertex bytes (position = first 3 LE f32 of each stride);
    /// stride < 12 or ragged length is InvalidVertexStorage (host admission;
    /// native strides are trusted). Empty input writes the Invalidate words
    /// (native LockVertices-null path). Only the bbox store mutates.
    pub fn update_mesh_level_bbox_from_bytes(
        &mut self,
        level: MeshLevelKey,
        bytes: &[u8],
        stride: u32,
    ) -> Result<(), VisualResourceError> {
        self.available()?;
        if stride < 12 {
            return Err(VisualResourceError::InvalidVertexStorage);
        }
        let stride = stride as usize;
        if !bytes.len().is_multiple_of(stride) {
            return Err(VisualResourceError::InvalidVertexStorage);
        }
        let count = bytes.len() / stride;
        if count == 0 {
            self.mesh_level_mut(level)?.bbox = Self::INVALID_MESH_BOUNDS;
            return Ok(());
        }
        let pos = |i: usize| {
            let word = |o: usize| f32::from_le_bytes(bytes[o..o + 4].try_into().unwrap());
            let base = i * stride;
            [word(base), word(base + 4), word(base + 8)]
        };
        let mut min = pos(0);
        let mut max = min;
        for i in 1..count {
            let p = pos(i);
            for a in 0..3 {
                if p[a] < min[a] {
                    min[a] = p[a];
                }
                if max[a] < p[a] {
                    max[a] = p[a];
                }
            }
        }
        self.mesh_level_mut(level)?.bbox = [min, max];
        Ok(())
    }
    /// LockVertices30e80 readonly quirk: the original ORs D3DLOCK_READONLY
    /// into an uninitialised automatic that the compiler placed in the dead
    /// `this` stack slot, so the effective flags are (stale_slot | 0x10).
    /// The host models the stale slot with the level key slot bits —
    /// deterministic, documented, tested.
    pub(crate) fn mesh_level_lock_flags(level_slot: u32, requested: u32) -> u32 {
        if requested & 1 != 0 {
            level_slot | 0x10
        } else {
            0
        }
    }
    fn increment(references: u32, key: ResourceKey) -> Result<u32, VisualResourceError> {
        references
            .checked_add(1)
            .filter(|&n| n <= i32::MAX as u32)
            .ok_or(VisualResourceError::ReferenceOverflow(key))
    }
    pub fn retain_material(&mut self, key: MaterialKey) -> Result<(), VisualResourceError> {
        self.available()?;
        let count = Self::increment(self.material(key)?.references, ResourceKey::Material(key))?;
        let material = self.material_mut(key)?;
        material.references = count;
        material.external_references += 1;
        Ok(())
    }
    fn backend<T, E>(
        &mut self,
        result: Result<T, E>,
    ) -> Result<T, VisualResourceOperationError<E>> {
        result.map_err(|error| {
            self.poisoned = true;
            VisualResourceOperationError::Backend(error)
        })
    }
    fn release_material_reference<B: VisualResourceBackend + ?Sized>(
        &mut self,
        key: MaterialKey,
        backend: &mut B,
    ) -> Result<u32, VisualResourceOperationError<B::Error>> {
        let count = self.material(key)?.references - 1;
        self.material_mut(key)?.references = count;
        if count != 0 {
            return Ok(count);
        }
        if self.material(key)?.animation.is_some() {
            // I3D_anim_material::~I3D_anim_material releases both owned arrays
            // from the back. Current texture pointers are aliases, not refs.
            let color_count = self
                .material(key)?
                .animation
                .as_ref()
                .unwrap()
                .textures
                .len();
            for index in (0..color_count).rev() {
                let texture = self.material(key)?.animation.as_ref().unwrap().textures[index];
                if let Some(texture) = texture {
                    self.backend(backend.release_texture(texture))?;
                }
            }
            {
                let material = self.material_mut(key)?;
                material.animation.as_mut().unwrap().textures.clear();
                material.texture = None;
            }
            let env_count = self
                .material(key)?
                .animation
                .as_ref()
                .unwrap()
                .env_textures
                .len();
            for index in (0..env_count).rev() {
                let texture = self.material(key)?.animation.as_ref().unwrap().env_textures[index];
                if let Some(texture) = texture {
                    self.backend(backend.release_texture(texture))?;
                }
            }
            {
                let material = self.material_mut(key)?;
                material.animation.as_mut().unwrap().env_textures.clear();
                material.env_texture = None;
            }
        } else {
            let texture = self.material(key)?.texture;
            let env_texture = self.material(key)?.env_texture;
            if let Some(texture) = texture {
                self.backend(backend.release_texture(texture))?;
            }
            if let Some(texture) = env_texture {
                self.backend(backend.release_texture(texture))?;
            }
        }
        self.materials[(key.slot - 1) as usize] = None;
        Ok(0)
    }
    pub fn release_material<B: VisualResourceBackend + ?Sized>(
        &mut self,
        key: MaterialKey,
        backend: &mut B,
    ) -> Result<u32, VisualResourceOperationError<B::Error>> {
        self.available()?;
        if self.material(key)?.external_references == 0 {
            return Err(VisualResourceError::MaterialReferenceOwned(key).into());
        }
        self.material_mut(key)?.external_references -= 1;
        self.release_material_reference(key, backend)
    }
    /// Equality is checked before any release, reference change or flag store.
    /// For replacement the native order is release old, store new, retain new.
    pub fn set_material<B: VisualResourceBackend + ?Sized>(
        &mut self,
        group: FaceGroupKey,
        material: Option<MaterialKey>,
        backend: &mut B,
    ) -> Result<(), VisualResourceOperationError<B::Error>> {
        self.available()?;
        let old = self.face_group(group)?.material;
        if let Some(key) = material {
            self.material(key)?;
        }
        if old == material {
            return Ok(());
        }
        if let Some(key) = material {
            Self::increment(self.material(key)?.references, ResourceKey::Material(key))?;
        }
        if let Some(key) = old {
            self.release_material_reference(key, backend)?;
        }
        self.face_group_mut(group)?.material = material;
        if let Some(key) = material {
            self.material_mut(key)?.references += 1;
        }
        Ok(())
    }
    /// LS3DF.dll SHA-256 e211c85009440d6c032f2074d79184f074a9a046574648745c2594b4cef178a6, RVA 0x305b0.
    /// Upstream working name I3D_face_group::SetFaces (mafia-re I3d_mesh.cpp:39-50), not an
    /// evidenced original symbol. Order-exact: null clears (free block, zero ib words,
    /// num_faces = 0, no allocation); else CreateFaces(num), 6-bytes-per-face copy,
    /// num_faces store. Material is untouched. Native counts are i32; larger inputs are
    /// rejected before effects (existing arena admission, not a native branch).
    pub fn set_faces<B: VisualResourceBackend + ?Sized>(
        &mut self,
        group: FaceGroupKey,
        faces: Option<&[I3dTriface]>,
        backend: &mut B,
    ) -> Result<(), VisualResourceOperationError<B::Error>> {
        self.available()?;
        let Some(faces) = faces else {
            let block = self.face_group(group)?.index_buffer;
            self.backend(backend.free_index_block(group, block))?;
            let current = self.face_group_mut(group)?;
            current.index_buffer = CompleteIndexBuffer::default();
            current.num_faces = 0;
            current.faces.clear();
            current.faces_locked = false;
            return Ok(());
        };
        if faces.len() > i32::MAX as usize {
            return Err(VisualResourceError::InvalidExternalIdentity.into());
        }
        let num = faces.len() as u32;
        self.create_faces(group, num, backend)?;
        // memcpy(dst, faces, num * 6) after allocation, then the counted store.
        let current = self.face_group_mut(group)?;
        debug_assert_eq!(current.faces.len(), faces.len());
        current.faces.copy_from_slice(faces);
        self.face_group_mut(group)?.num_faces = num;
        Ok(())
    }
    /// LS3DF.dll SHA-256 e211c85009440d6c032f2074d79184f074a9a046574648745c2594b4cef178a6, RVA 0x30610.
    /// Upstream working name I3D_face_group::CreateFaces (mafia-re I3d_mesh.cpp:54-66), not an
    /// evidenced original symbol. Order-exact: free old block, zero ib words, alloc num*3
    /// indices (usage 0x10), fail word (num_faces = 0, OOM log, ErrorHandler FATAL with
    /// 0x80000002, NULL), else num_faces store with the Lock-pointer tail. The host
    /// allocation failure maps to the native FATAL OOM: effects retained, arena poisoned,
    /// `Err` in place of the NULL return. Zero admits an empty store (native alloc-zero
    /// behavior is not evidenced). The native tail returns the acquired Lock pointer;
    /// this port stores and serves it on `get_faces` instead (same observable bytes;
    /// no lock flag is set here).
    pub fn create_faces<B: VisualResourceBackend + ?Sized>(
        &mut self,
        group: FaceGroupKey,
        num: u32,
        backend: &mut B,
    ) -> Result<(), VisualResourceOperationError<B::Error>> {
        self.available()?;
        if num > i32::MAX as u32 {
            return Err(VisualResourceError::InvalidExternalIdentity.into());
        }
        let block = self.face_group(group)?.index_buffer;
        self.backend(backend.free_index_block(group, block))?;
        let current = self.face_group_mut(group)?;
        current.index_buffer = CompleteIndexBuffer::default();
        current.num_faces = 0;
        current.faces.clear();
        current.faces_locked = false;
        let count = num as usize;
        if self
            .face_group_mut(group)?
            .faces
            .try_reserve(count)
            .is_err()
        {
            self.poisoned = true;
            return Err(VisualResourceError::HostAllocation.into());
        }
        let current = self.face_group_mut(group)?;
        current.faces.resize(count, [0; 3]);
        current.num_faces = num;
        Ok(())
    }
    /// LS3DF.dll SHA-256 e211c85009440d6c032f2074d79184f074a9a046574648745c2594b4cef178a6, RVA 0x30690.
    /// Upstream working name I3D_face_group::GetFaces (mafia-re I3d_mesh.cpp:70-75), not an
    /// evidenced original symbol. Returns `None` exactly when num_faces == 0 (native NULL;
    /// not an error), else borrows the live CPU array and records the lock. The native
    /// Lock path's manager resolve/relocate interior (realloc, pointer-array compaction
    /// over globals, virtual +0x30/+0x2c calls) is backend-owned and not modeled here;
    /// the managed layer pairs this with the existing index-buffer lock.
    pub fn get_faces(
        &mut self,
        group: FaceGroupKey,
    ) -> Result<Option<&[I3dTriface]>, VisualResourceError> {
        self.available()?;
        let record = self.face_group_mut(group)?;
        if record.num_faces == 0 {
            return Ok(None);
        }
        record.faces_locked = true;
        Ok(Some(&record.faces))
    }
    /// LS3DF.dll SHA-256 e211c85009440d6c032f2074d79184f074a9a046574648745c2594b4cef178a6, RVA 0x30780.
    /// Upstream working name I3D_face_group::UnlockFaces (mafia-re I3d_mesh.cpp:79-82), not an
    /// evidenced original symbol. Clears the host lock flag. Idempotent like the native
    /// unconditional Unlock call (no locked-check exists natively; none is invented).
    /// The graphics unlock half lives in the managed layer.
    pub fn unlock_faces(&mut self, group: FaceGroupKey) -> Result<(), VisualResourceError> {
        self.available()?;
        self.face_group_mut(group)?.faces_locked = false;
        Ok(())
    }
    /// LS3DF.dll SHA-256 e211c85009440d6c032f2074d79184f074a9a046574648745c2594b4cef178a6, RVA 0x30800.
    /// Upstream working name I3D_face_group::Duplicate (mafia-re I3d_mesh.cpp:86-93), not an
    /// evidenced original symbol. Order-exact: CreateFaces(src num), memcpy num*6 bytes,
    /// num_faces re-store, SetMaterial(src material); always I3D_OK (0). Reuses
    /// `create_faces` (free-first) and `set_material` (release-old/store/retain-new).
    /// Follows the `copy_material` word-return + poison discipline.
    /// Host policy: the source array is cloned before the free-first prefix, so a
    /// self-duplicate copies from the snapshot instead of freed storage (native has
    /// no self-check and would copy from freed memory — the snapshot is a host
    /// safety disclosure, not native mirroring). Manager-intake groups (no CPU
    /// bytes) project as num_faces with an empty array: the count is duplicated,
    /// the bytes stay backend-owned.
    pub fn duplicate_face_group<B: VisualResourceBackend + ?Sized>(
        &mut self,
        destination: FaceGroupKey,
        source: FaceGroupKey,
        backend: &mut B,
    ) -> Result<i32, VisualResourceOperationError<B::Error>> {
        self.available()?;
        let num = self.face_group(source)?.num_faces;
        self.face_group(destination)?;
        let material = self.face_group(source)?.material;
        // Source snapshot before the destination mutation prefix (backend contract
        // forbids synchronous arena mutation, so the clone cannot go stale).
        let source_faces = self.face_group(source)?.faces.clone();
        self.create_faces(destination, num, backend)?;
        // create_faces sized the array to exactly num; the snapshot is at most
        // num long (equal for CPU groups, empty for manager-intake groups), so
        // no further reservation can fail here — the create_faces OOM path
        // already covers real allocation failure.
        let destination_record = self.face_group_mut(destination)?;
        destination_record.faces.clear();
        destination_record.faces.extend_from_slice(&source_faces);
        destination_record.num_faces = num;
        self.set_material(destination, material, backend)?;
        Ok(0)
    }
    /// LS3DF.dll SHA-256 e211c85009440d6c032f2074d79184f074a9a046574648745c2594b4cef178a6, RVA 0x30860.
    /// Upstream working name I3D_face_group::DetachMaterial (mafia-re I3d_mesh.cpp:97-117), not an
    /// evidenced original symbol. Order-exact: null or ref < 2 returns I3D_OK with no effects;
    /// else create plain/animated material (MATF_ANIMATED 0x0400_0000 selects), Duplicate into
    /// it (fail: release new + propagate), else release old + raw store (transferred creator
    /// reference, no AddRef — deliberately not `set_material`). Create failure maps to the
    /// native FATAL OOM (poison + OUTOFMEM word); Duplicate failure is non-fatal like the
    /// native `return r` (host backend errors have no LS3D word, so `Err` + convention
    /// poison). Native ref compare is signed i32; the u32 `>= 2` is equivalent over the
    /// admitted non-negative domain.
    pub fn detach_face_group_material<B: VisualResourceBackend + ?Sized>(
        &mut self,
        group: FaceGroupKey,
        backend: &mut B,
    ) -> Result<i32, VisualResourceOperationError<B::Error>> {
        self.available()?;
        let Some(source) = self.face_group(group)?.material else {
            return Ok(0);
        };
        if self.material(source)?.references < 2 {
            return Ok(0);
        }
        let animated = self.material(source)?.flags & 0x0400_0000 != 0;
        let fresh = if animated {
            self.create_animated_material()
        } else {
            self.create_material()
        };
        let fresh = match fresh {
            Ok(key) => key,
            Err(_) => {
                self.poisoned = true;
                return Ok(0x80000002u32 as i32);
            }
        };
        if let Err(error) = self.copy_material(fresh, Some(source), backend) {
            // Native mat->Release(): drop the partial duplicate's texture refs + record.
            // Cleanup traffic poisons through backend() on its own; the Duplicate word wins.
            if self.release_material_reference(fresh, backend).is_err() {
                // Original error wins, exactly like the presaved-close helpers.
            }
            return Err(error);
        }
        self.release_material_reference(source, backend)?;
        self.face_group_mut(group)?.material = Some(fresh);
        Ok(0)
    }
    pub fn set_texture<B: VisualResourceBackend + ?Sized>(
        &mut self,
        key: MaterialKey,
        texture: Option<TextureKey>,
        backend: &mut B,
    ) -> Result<(), VisualResourceOperationError<B::Error>> {
        self.available()?;
        let old = self.material(key)?.texture;
        if self.material(key)?.animation.is_some() {
            return Err(VisualResourceError::AnimatedMaterialRequiresDerivedCopy.into());
        }
        if texture.is_some_and(|t| t.0 == 0) {
            return Err(VisualResourceError::InvalidExternalIdentity.into());
        }
        if old == texture {
            return Ok(());
        }
        if let Some(old) = old {
            self.backend(backend.release_texture(old))?;
        }
        let material = self.material_mut(key)?;
        material.flags &= 0x1bfbffff;
        material.texture = texture;
        if let Some(texture) = texture {
            self.backend(backend.retain_texture(texture))?;
            let flags = self.backend(backend.texture_flags(texture))?;
            let material = self.material_mut(key)?;
            if flags & 0x6 != 0 {
                material.flags |= 0x40000000;
            }
            if flags & 0x8 != 0 {
                material.flags |= 0x20000000;
                if flags & 0x100 != 0 {
                    material.flags |= 0x40000000;
                }
            }
            material.flags |= 0x40000;
        }
        Ok(())
    }
    pub fn set_env_texture<B: VisualResourceBackend + ?Sized>(
        &mut self,
        key: MaterialKey,
        texture: Option<TextureKey>,
        backend: &mut B,
    ) -> Result<(), VisualResourceOperationError<B::Error>> {
        self.available()?;
        let old = self.material(key)?.env_texture;
        if self.material(key)?.animation.is_some() {
            return Err(VisualResourceError::AnimatedMaterialRequiresDerivedCopy.into());
        }
        if texture.is_some_and(|t| t.0 == 0) {
            return Err(VisualResourceError::InvalidExternalIdentity.into());
        }
        if old == texture {
            return Ok(());
        }
        if let Some(old) = old {
            self.backend(backend.release_texture(old))?;
        }
        self.material_mut(key)?.env_texture = texture;
        if let Some(texture) = texture {
            self.backend(backend.retain_texture(texture))?;
            self.material_mut(key)?.flags |= 0x80000;
        } else {
            self.material_mut(key)?.flags &= !0x80000;
        }
        Ok(())
    }
    /// LS3DF.dll SHA-256 e211c85009440d6c032f2074d79184f074a9a046574648745c2594b4cef178a6, RVA 0x2af20.
    /// Upstream working name I3D_material::SetAmbient (mafia-re I3d_material.cpp:63-69), not an
    /// evidenced original symbol. Copies the 3-word color into ambient (member +0x14) with plain
    /// 32-bit stores and returns I3D_OK. No backend effects.
    pub fn set_material_ambient(
        &mut self,
        key: MaterialKey,
        color: [f32; 3],
    ) -> Result<(), VisualResourceError> {
        self.available()?;
        self.material_mut(key)?.ambient = color;
        Ok(())
    }
    /// LS3DF.dll SHA-256 e211c85009440d6c032f2074d79184f074a9a046574648745c2594b4cef178a6, RVA 0x2af40.
    /// Upstream working name I3D_material::SetDiffuse (mafia-re I3d_material.cpp:71-77), not an
    /// evidenced original symbol. Copies the 3-word color into diffuse (member +0x20) with plain
    /// 32-bit stores and returns I3D_OK. No backend effects.
    pub fn set_material_diffuse(
        &mut self,
        key: MaterialKey,
        color: [f32; 3],
    ) -> Result<(), VisualResourceError> {
        self.available()?;
        self.material_mut(key)?.diffuse = color;
        Ok(())
    }
    /// LS3DF.dll SHA-256 e211c85009440d6c032f2074d79184f074a9a046574648745c2594b4cef178a6, RVA 0x2af60.
    /// Upstream working name I3D_material::SetEmissive (mafia-re I3d_material.cpp:79-85), not an
    /// evidenced original symbol. Copies the 3-word color into emissive (member +0x2c) with plain
    /// 32-bit stores and returns I3D_OK. No backend effects.
    pub fn set_material_emissive(
        &mut self,
        key: MaterialKey,
        color: [f32; 3],
    ) -> Result<(), VisualResourceError> {
        self.available()?;
        self.material_mut(key)?.emissive = color;
        Ok(())
    }
    /// LS3DF.dll SHA-256 e211c85009440d6c032f2074d79184f074a9a046574648745c2594b4cef178a6, RVA 0x2af80.
    /// Upstream working name I3D_material::SetAlpha (mafia-re I3d_material.cpp:87-93), not an
    /// evidenced original symbol. The native x87 FLD/FSTP pair is an exact 32-bit store, so a
    /// plain f32 assignment preserves bits with no rounding policy involved. Returns I3D_OK.
    /// No backend effects.
    pub fn set_material_alpha(
        &mut self,
        key: MaterialKey,
        alpha: f32,
    ) -> Result<(), VisualResourceError> {
        self.available()?;
        self.material_mut(key)?.alpha = alpha;
        Ok(())
    }
    /// LS3DF.dll SHA-256 e211c85009440d6c032f2074d79184f074a9a046574648745c2594b4cef178a6, RVA 0x2b120.
    /// Upstream working name I3D_material::Set2Sided (mafia-re I3d_material.cpp:175-181), not an
    /// evidenced original symbol. ORs MATF_TWO_SIDED (0x10000000) into flags (+0x8), preserving
    /// every other bit, and returns I3D_OK. No backend effects.
    pub fn set_material_two_sided(&mut self, key: MaterialKey) -> Result<(), VisualResourceError> {
        self.available()?;
        self.material_mut(key)?.flags |= 0x10000000;
        Ok(())
    }
    /// LS3DF.dll SHA-256 e211c85009440d6c032f2074d79184f074a9a046574648745c2594b4cef178a6, RVA 0x2b130.
    /// Upstream working name I3D_material::SetEnvType (mafia-re I3d_material.cpp:183-189), not an
    /// evidenced original symbol. `(flags & !MATF_ENVMAP_BLEND) | (blend << MATF_ENVMAP_BLEND_SHIFT)`
    /// in 32-bit arithmetic: the input is shifted but never masked, so high bits survive into
    /// flags exactly as the native SHL/OR pair leaves them. Returns I3D_OK. No backend effects.
    pub fn set_material_env_type(
        &mut self,
        key: MaterialKey,
        blend: u32,
    ) -> Result<(), VisualResourceError> {
        self.available()?;
        let material = self.material_mut(key)?;
        material.flags = (material.flags & !0x700) | (blend << 8);
        Ok(())
    }
    /// LS3DF.dll SHA-256 e211c85009440d6c032f2074d79184f074a9a046574648745c2594b4cef178a6, RVA 0x2b150.
    /// Upstream working name I3D_material::SetEnvMode (mafia-re I3d_material.cpp:191-197), not an
    /// evidenced original symbol. `(flags & !MATF_ENVMAP_MODE) | (mode << MATF_ENVMAP_MODE_SHIFT)`
    /// in 32-bit arithmetic; the input is never masked. Returns I3D_OK. No backend effects.
    pub fn set_material_env_mode(
        &mut self,
        key: MaterialKey,
        mode: u32,
    ) -> Result<(), VisualResourceError> {
        self.available()?;
        let material = self.material_mut(key)?;
        material.flags = (material.flags & !0x7000) | (mode << 12);
        Ok(())
    }
    /// LS3DF.dll SHA-256 e211c85009440d6c032f2074d79184f074a9a046574648745c2594b4cef178a6, RVA 0x2b170.
    /// Upstream working name I3D_material::SetEnvScale (mafia-re I3d_material.cpp:199-205), not an
    /// evidenced original symbol. `(flags & !MATF_ENVMAP_SCALE) | scale`: full-word OR with no
    /// shift and no input mask. Returns I3D_OK. No backend effects.
    pub fn set_material_env_scale(
        &mut self,
        key: MaterialKey,
        scale: u32,
    ) -> Result<(), VisualResourceError> {
        self.available()?;
        let material = self.material_mut(key)?;
        material.flags = (material.flags & !0xff) | scale;
        Ok(())
    }
    /// LS3DF.dll SHA-256 e211c85009440d6c032f2074d79184f074a9a046574648745c2594b4cef178a6,
    /// RVA 0x2cd80, VA 0x1002cd80.
    /// I3D_material::IsCkey (mafia-re ls3df/I3D/I3D.h:3924-3929), evidenced
    /// original symbol. Returns `flags & MATF_CKEY_ALPHA` (0x20000000): the
    /// full mask word when color-key alpha testing is set, else zero. No
    /// backend effects and no lazy texture evaluation.
    pub fn material_is_ckey(&self, key: MaterialKey) -> Result<u32, VisualResourceError> {
        self.available()?;
        Ok(self.material(key)?.flags & 0x2000_0000)
    }
    /// LS3DF.dll SHA-256 e211c85009440d6c032f2074d79184f074a9a046574648745c2594b4cef178a6,
    /// RVA 0x2cd90, VA 0x1002cd90.
    /// I3D_material::IsAnimated (mafia-re ls3df/I3D/I3D.h:3930-3935), evidenced
    /// original symbol. Returns `flags & MATF_ANIMATED` (0x04000000): the
    /// full mask word when the animated frame path is set, else zero. No
    /// backend effects.
    pub fn material_is_animated(&self, key: MaterialKey) -> Result<u32, VisualResourceError> {
        self.available()?;
        Ok(self.material(key)?.flags & 0x0400_0000)
    }
    /// Working name material_alpha_value (no LS3DF FUNCTION marker; inline
    /// I3D.h:3963 `GetAlpha`, no out-of-line body to verify).
    /// Reason: the upstream header defines it inline (`return alpha`), so
    /// there is no entry RVA to claim. Returns the stored alpha word
    /// verbatim without invoking the animated `UpdateTexture` path that the
    /// separate `GetTexture` accessor uses. No backend effects.
    pub fn material_alpha_value(&self, key: MaterialKey) -> Result<f32, VisualResourceError> {
        self.available()?;
        Ok(self.material(key)?.alpha)
    }
    /// LS3DF.dll SHA-256 e211c85009440d6c032f2074d79184f074a9a046574648745c2594b4cef178a6,
    /// RVA 0x2b040. Upstream working name I3D_material::SetEnvTextureEx
    /// (mafia-re I3d_material.cpp:138-156; blend/mode/alpha are upstream
    /// working names), not an evidenced original symbol. Order-exact:
    /// inequality swap (release old, store new, retain new), unconditional
    /// env_alpha store, then flag merge `((mode|0x80)<<4|blend)<<8` over
    /// cleared 0x7700 blend/mode bits, or ENVMAP clear for null. Unlike
    /// set_env_texture, a same-texture call still stores env_alpha and
    /// recomputes blend/mode; only refcount traffic is skipped. Shifts are
    /// full-width u32 (spill preserved); f32 alpha stored bit-exact.
    /// Always I3D_OK; backend errors retain effects and poison.
    /// Host guard: animated records are rejected (alias invariant — the frame
    /// arrays own the current aliases); native has no such branch and would
    /// write the fields through.
    pub fn set_env_texture_ex<B: VisualResourceBackend + ?Sized>(
        &mut self,
        key: MaterialKey,
        texture: Option<TextureKey>,
        blend: u32,
        mode: u32,
        alpha: f32,
        backend: &mut B,
    ) -> Result<(), VisualResourceOperationError<B::Error>> {
        self.available()?;
        let old = self.material(key)?.env_texture;
        if self.material(key)?.animation.is_some() {
            return Err(VisualResourceError::AnimatedMaterialRequiresDerivedCopy.into());
        }
        if texture.is_some_and(|t| t.0 == 0) {
            return Err(VisualResourceError::InvalidExternalIdentity.into());
        }
        if old != texture {
            if let Some(old) = old {
                self.backend(backend.release_texture(old))?;
            }
            self.material_mut(key)?.env_texture = texture;
            if let Some(texture) = texture {
                self.backend(backend.retain_texture(texture))?;
            }
        }
        self.material_mut(key)?.env_alpha = alpha;
        if texture.is_some() {
            let material = self.material_mut(key)?;
            material.flags = material.flags & 0xffff_88ff | ((mode | 0x80) << 4 | blend) << 8;
        } else {
            self.material_mut(key)?.flags &= !0x80000;
        }
        Ok(())
    }
    /// Host ownership intake. The chain's head must be unattached; a tail has
    /// exactly one incoming owner and cannot be independently destroyed.
    pub fn link_next(
        &mut self,
        group: FaceGroupKey,
        next: FaceGroupKey,
    ) -> Result<(), VisualResourceError> {
        self.available()?;
        let head = self.face_group(group)?;
        let tail = self.face_group(next)?;
        if head.owner.is_some() {
            return Err(VisualResourceError::FaceGroupOwned(group));
        }
        if tail.owner.is_some() {
            return Err(VisualResourceError::FaceGroupOwned(next));
        }
        if head.next.is_some() {
            return Err(VisualResourceError::InvalidFaceGroupChain);
        }
        let chain = self.chain(next)?;
        if chain.contains(&group) {
            return Err(VisualResourceError::InvalidFaceGroupChain);
        }
        self.face_group_mut(group)?.next = Some(next);
        self.face_group_mut(next)?.owner = Some(FaceGroupOwner::Next(group));
        Ok(())
    }
    fn chain(&self, head: FaceGroupKey) -> Result<Vec<FaceGroupKey>, VisualResourceError> {
        let mut chain = Vec::new();
        let mut at = Some(head);
        while let Some(key) = at {
            if chain.len() >= self.face_groups.len() {
                return Err(VisualResourceError::InvalidFaceGroupChain);
            }
            let group = self.face_group(key)?;
            if let Some(&previous) = chain.last() {
                if group.owner != Some(FaceGroupOwner::Next(previous)) {
                    return Err(VisualResourceError::InvalidFaceGroupChain);
                }
            }
            if let Some(material) = group.material {
                self.material(material)?;
            }
            chain
                .try_reserve(1)
                .map_err(|_| VisualResourceError::HostAllocation)?;
            chain.push(key);
            at = group.next;
        }
        Ok(chain)
    }
    pub fn install_index_block(
        &mut self,
        group: FaceGroupKey,
        num_faces: u32,
        block: CompleteIndexBuffer,
    ) -> Result<(), VisualResourceError> {
        self.available()?;
        let current = self.face_group(group)?;
        if current.num_faces != 0 || current.index_buffer != CompleteIndexBuffer::default() {
            return Err(VisualResourceError::StorageAlreadyInstalled);
        }
        if num_faces > i32::MAX as u32
            || block.buffer.is_some_and(|b| b.0 == 0)
            || block.graphics.is_some_and(|b| b.0 == 0)
        {
            return Err(VisualResourceError::InvalidExternalIdentity);
        }
        if block.buffer.is_some()
            && self
                .face_groups
                .iter()
                .flatten()
                .any(|g| g.index_buffer.buffer == block.buffer && g.index_buffer.base == block.base)
        {
            return Err(VisualResourceError::BufferBlockAlreadyOwned);
        }
        let current = self.face_group_mut(group)?;
        current.num_faces = num_faces;
        current.index_buffer = block;
        Ok(())
    }
    fn check_mesh_level_storage_fresh(
        &self,
        level: MeshLevelKey,
    ) -> Result<(), VisualResourceError> {
        let current = self.mesh_level(level)?;
        if current.storage_installed
            || current.references != 1
            || current.external_references != 1
            || current.orphaned_references != 0
        {
            return Err(VisualResourceError::StorageAlreadyInstalled);
        }
        Ok(())
    }
    /// Shared host-intake preflight. No ownership changes or backend effects.
    /// The bridge uses this before allocating a manager block; the installer
    /// repeats it to preserve its independent public admission contract.
    pub(crate) fn check_mesh_level_storage_intake(
        &self,
        level: MeshLevelKey,
        head: Option<FaceGroupKey>,
    ) -> Result<u32, VisualResourceError> {
        self.available()?;
        self.check_mesh_level_storage_fresh(level)?;
        let count = if let Some(head) = head {
            if self.face_group(head)?.owner.is_some() {
                return Err(VisualResourceError::FaceGroupOwned(head));
            }
            u32::try_from(self.chain(head)?.len())
                .map_err(|_| VisualResourceError::IdentityOverflow)?
        } else {
            0
        };
        Ok(count)
    }
    pub fn install_mesh_level_storage(
        &mut self,
        level: MeshLevelKey,
        num_vertices: u32,
        block: CompleteVertexBuffer,
        head: Option<FaceGroupKey>,
    ) -> Result<(), VisualResourceError> {
        self.available()?;
        self.check_mesh_level_storage_fresh(level)?;
        if num_vertices > i32::MAX as u32 || block.graphics.is_some_and(|b| b.0 == 0) {
            return Err(VisualResourceError::InvalidExternalIdentity);
        }
        match block.buffer {
            Some(VertexBufferPointer::Managed(key)) if num_vertices == 0 || key.0 == 0 => {
                return Err(VisualResourceError::InvalidVertexStorage);
            }
            Some(VertexBufferPointer::RawBytes(key)) if num_vertices != 0 || key.0 == 0 => {
                return Err(VisualResourceError::InvalidVertexStorage);
            }
            _ => {}
        }
        if block.buffer.is_some()
            && self.mesh_levels.iter().flatten().any(|level| {
                match (level.vertex_buffer.buffer, block.buffer) {
                    (
                        Some(VertexBufferPointer::Managed(a)),
                        Some(VertexBufferPointer::Managed(b)),
                    ) => a == b && level.vertex_buffer.base == block.base,
                    (
                        Some(VertexBufferPointer::RawBytes(a)),
                        Some(VertexBufferPointer::RawBytes(b)),
                    ) => a == b,
                    _ => false,
                }
            })
        {
            return Err(VisualResourceError::BufferBlockAlreadyOwned);
        }
        let count = self.check_mesh_level_storage_intake(level, head)?;
        if let Some(head) = head {
            self.face_group_mut(head)?.owner = Some(FaceGroupOwner::MeshLevel(level));
        }
        let current = self.mesh_level_mut(level)?;
        current.num_vertices = num_vertices;
        current.vertex_buffer = block;
        current.num_fgroups = count;
        current.fgroups = head;
        current.storage_installed = true;
        Ok(())
    }
    fn destroy_chain<B: VisualResourceBackend + ?Sized>(
        &mut self,
        chain: &[FaceGroupKey],
        backend: &mut B,
    ) -> Result<(), VisualResourceOperationError<B::Error>> {
        for &key in chain {
            let group = self.face_group(key)?;
            let material = group.material;
            let block = group.index_buffer;
            if let Some(material) = material {
                self.release_material_reference(material, backend)?;
            }
            self.backend(backend.free_index_block(key, block))?;
        }
        // Recursive native delete frees allocations tail first, after all
        // material/IB callbacks. Preserve that order without host recursion.
        for &key in chain.iter().rev() {
            self.face_groups[(key.slot - 1) as usize] = None;
        }
        Ok(())
    }
    pub fn destroy_face_group<B: VisualResourceBackend + ?Sized>(
        &mut self,
        key: FaceGroupKey,
        backend: &mut B,
    ) -> Result<(), VisualResourceOperationError<B::Error>> {
        self.available()?;
        if self.face_group(key)?.owner.is_some() {
            return Err(VisualResourceError::FaceGroupOwned(key).into());
        }
        let chain = self.chain(key)?;
        self.destroy_chain(&chain, backend)
    }
    pub fn retain_mesh_level(&mut self, key: MeshLevelKey) -> Result<(), VisualResourceError> {
        self.available()?;
        let count = Self::increment(
            self.mesh_level(key)?.references,
            ResourceKey::MeshLevel(key),
        )?;
        let level = self.mesh_level_mut(key)?;
        level.references = count;
        level.external_references += 1;
        Ok(())
    }
    pub fn release_mesh_level<B: VisualResourceBackend + ?Sized>(
        &mut self,
        key: MeshLevelKey,
        backend: &mut B,
    ) -> Result<u32, VisualResourceOperationError<B::Error>> {
        self.available()?;
        if self.mesh_level(key)?.external_references == 0 {
            return Err(VisualResourceError::MeshLevelReferenceOwned(key).into());
        }
        // Reserve/validate destruction traversal before consuming external
        // ownership. A host allocation rejection has no native-order prefix.
        let chain = if self.mesh_level(key)?.references == 1 {
            self.mesh_level(key)?
                .fgroups
                .map(|head| self.chain(head))
                .transpose()?
        } else {
            None
        };
        self.mesh_level_mut(key)?.external_references -= 1;
        self.release_mesh_level_reference(key, chain, backend)
    }
    fn release_mesh_level_reference<B: VisualResourceBackend + ?Sized>(
        &mut self,
        key: MeshLevelKey,
        prepared_chain: Option<Vec<FaceGroupKey>>,
        backend: &mut B,
    ) -> Result<u32, VisualResourceOperationError<B::Error>> {
        let level = self.mesh_level(key)?;
        let chain = if level.references == 1 {
            match prepared_chain {
                Some(chain) => Some(chain),
                None => level.fgroups.map(|head| self.chain(head)).transpose()?,
            }
        } else {
            None
        };
        let count = self.mesh_level(key)?.references - 1;
        self.mesh_level_mut(key)?.references = count;
        if count != 0 {
            return Ok(count);
        }
        if let Some(chain) = chain {
            self.destroy_chain(&chain, backend)?;
        }
        let level = self.mesh_level(key)?;
        let block = level.vertex_buffer;
        if let Some(VertexBufferPointer::RawBytes(bytes)) = block.buffer {
            self.backend(backend.free_raw_vertices(key, bytes))?;
        } else {
            self.backend(backend.free_vertex_block(key, block))?;
        }
        self.mesh_levels[(key.slot - 1) as usize] = None;
        Ok(0)
    }
    pub fn retain_mesh_object(&mut self, key: MeshObjectKey) -> Result<(), VisualResourceError> {
        self.available()?;
        let count = Self::increment(
            self.mesh_object(key)?.references,
            ResourceKey::MeshObject(key),
        )?;
        self.mesh_object_mut(key)?.references = count;
        Ok(())
    }
    /// Original SetLOD for nonnegative signed indices. Native invalid-parameter
    /// results for indices 10..=i32::MAX become InvalidLodIndex. Higher u32 inputs
    /// represent excluded native negative-index memory access and are rejected
    /// as UnsupportedLodIndex before any ownership changes.
    /// Null replacement truncates num_lods but never clears higher slots.
    pub fn set_lod<B: VisualResourceBackend + ?Sized>(
        &mut self,
        key: MeshObjectKey,
        level: Option<MeshLevelKey>,
        index: u32,
        backend: &mut B,
    ) -> Result<(), VisualResourceOperationError<B::Error>> {
        self.available()?;
        if index > i32::MAX as u32 {
            return Err(VisualResourceError::UnsupportedLodIndex(index).into());
        }
        if index >= 10 {
            return Err(VisualResourceError::InvalidLodIndex(index).into());
        }
        let old = self.mesh_object(key)?.levels[index as usize];
        if let Some(level) = level {
            self.mesh_level(level)?;
        }
        if old != level {
            if let Some(level) = level {
                Self::increment(
                    self.mesh_level(level)?.references,
                    ResourceKey::MeshLevel(level),
                )?;
            }
            if let Some(old) = old {
                if let Err(error) = self.release_mesh_level_reference(old, None, backend) {
                    self.mesh_object_mut(key)?.bounds_available = false;
                    return Err(error);
                }
            }
            self.mesh_object_mut(key)?.levels[index as usize] = level;
            if let Some(level) = level {
                self.mesh_level_mut(level)?.references += 1;
                let object = self.mesh_object_mut(key)?;
                if object.num_lods <= index {
                    object.num_lods = index + 1;
                }
            } else {
                let object = self.mesh_object_mut(key)?;
                if object.num_lods > index {
                    object.num_lods = index;
                }
            }
        } else if level.is_none() {
            return Ok(());
        }
        // Ownership stores precede original UpdateBoundVolume. Host numeric
        // guards retain them and preceding projected bound stores, then poison;
        // the original has no arithmetic-error branch.
        self.update_mesh_bound_volume(key)?;
        Ok(())
    }
    pub fn update_mesh_bound_volume(
        &mut self,
        key: MeshObjectKey,
    ) -> Result<(), VisualResourceError> {
        self.available()?;
        let object = self.mesh_object(key)?;
        let count = object.num_lods as usize;
        let mut boxes = [None; 10];
        for (index, bbox) in boxes.iter_mut().enumerate().take(count) {
            if let Some(level) = object.levels[index] {
                *bbox = Some(self.mesh_level(level)?.bbox);
            }
        }
        let object = self.mesh_object_mut(key)?;
        object.bounds_available = false;
        let result = update_mesh_bounds(&mut object.bounds, &boxes[..count]);
        if let Err(error) = result {
            self.poisoned = true;
            return Err(VisualResourceError::MeshBounds(error));
        }
        self.mesh_object_mut(key)?.bounds_available = true;
        Ok(())
    }
    /// Forward release rereads the active count, as the original does, within
    /// the serialized nonreentrant backend domain. Higher hidden slots are not
    /// released. Their native leaked references remain as explicit orphan counts.
    pub fn release_mesh_object<B: VisualResourceBackend + ?Sized>(
        &mut self,
        key: MeshObjectKey,
        backend: &mut B,
    ) -> Result<u32, VisualResourceOperationError<B::Error>> {
        self.available()?;
        let count = self.mesh_object(key)?.references - 1;
        self.mesh_object_mut(key)?.references = count;
        if count != 0 {
            return Ok(count);
        }
        // Cache bits remain diagnostic while owned levels are being destroyed.
        self.mesh_object_mut(key)?.bounds_available = false;
        let result = (|| {
            let mut index = 0;
            while index < self.mesh_object(key)?.num_lods {
                if let Some(level) = self.mesh_object(key)?.levels[index as usize] {
                    self.release_mesh_level_reference(level, None, backend)?;
                }
                index += 1;
            }
            let object = self.mesh_object(key)?;
            let hidden = object.levels;
            let start = object.num_lods as usize;
            for level in hidden[start..].iter().flatten() {
                // Bookkeeping changes ownership, not the original ref count.
                self.mesh_level_mut(*level)?.orphaned_references += 1;
            }
            self.mesh_objects[(key.slot - 1) as usize] = None;
            Ok::<_, VisualResourceOperationError<B::Error>>(0)
        })();
        if result.is_err() {
            self.poisoned = true;
        }
        result
    }
    /// LS3DF.dll SHA-256 e211c85009440d6c032f2074d79184f074a9a046574648745c2594b4cef178a6, RVA 0x313f0.
    /// Upstream working name I3D_mesh_object::GetLOD (mafia-re I3d_mesh.cpp:413-416), not an
    /// evidenced original symbol. Single indexed load levels[index] (Ghidra listing
    /// MOV EAX,[EAX+ECX*4+0xc]; RET 8; procedure null, vtable DATA xref .rdata:0x1009c034).
    /// No native bound/null branch exists. Host guards mirror set_lod; slots returned
    /// verbatim incl. None and above-num_lods residue. Read-only: available on poisoned arenas.
    pub fn get_lod(
        &self,
        key: MeshObjectKey,
        index: u32,
    ) -> Result<Option<MeshLevelKey>, VisualResourceError> {
        if index > i32::MAX as u32 {
            return Err(VisualResourceError::UnsupportedLodIndex(index));
        }
        if index >= 10 {
            return Err(VisualResourceError::InvalidLodIndex(index));
        }
        Ok(self.mesh_object(key)?.levels[index as usize])
    }
    /// LS3DF.dll SHA-256 e211c85009440d6c032f2074d79184f074a9a046574648745c2594b4cef178a6, RVA 0x31750.
    /// Upstream working name I3D_mesh_object::IsCompatible (mafia-re I3d_mesh.cpp:525-537), not an
    /// evidenced original symbol. FULL ten-slot predicate (not num_lods prefix):
    /// num_lods equality, per-slot null symmetry, num_vertices u32 equality
    /// (listing CMP early-false; per-slot loop with vertex-count CMP; RET 8 both exits).
    /// Float policy: no float participates — bbox, lod_dist, mesh_flags,
    /// env_scale, materials, face counts ignored; NaN/-0.0 cannot affect it.
    /// Read-only: available on poisoned arenas.
    pub fn is_mesh_compatible(
        &self,
        first: MeshObjectKey,
        second: MeshObjectKey,
    ) -> Result<bool, VisualResourceError> {
        let a = self.mesh_object(first)?;
        let b = self.mesh_object(second)?;
        if a.num_lods != b.num_lods {
            return Ok(false);
        }
        for slot in 0..10 {
            match (a.levels[slot], b.levels[slot]) {
                (None, None) => {}
                (None, Some(_)) | (Some(_), None) => return Ok(false),
                (Some(x), Some(y)) => {
                    if self.mesh_level(x)?.num_vertices != self.mesh_level(y)?.num_vertices {
                        return Ok(false);
                    }
                }
            }
        }
        Ok(true)
    }
    /// LS3DF.dll SHA-256 e211c85009440d6c032f2074d79184f074a9a046574648745c2594b4cef178a6, RVA 0x317a0.
    /// Upstream working name I3D_mesh_object::GetStats (mafia-re I3d_mesh.cpp:541-555), not an
    /// evidenced original symbol. size 0x6c (listing MOV [EAX],0x6c); num_lods
    /// PREFIX accumulation (unlike IsCompatible/Detach); NumFaces +0x10 vcall;
    /// vertex_bytes = verts<<5 (I3D_vertex 32B), face_bytes = (faces*3)<<1
    /// (I3D_triface 6B). wrapping_* reproduces 32-bit wrap; native has no
    /// failure path. None inside the prefix is skipped (host admission; native
    /// would fault). Read-only: available on poisoned arenas.
    pub fn mesh_object_stats(
        &self,
        key: MeshObjectKey,
    ) -> Result<I3dMeshStats, VisualResourceError> {
        let object = self.mesh_object(key)?;
        let mut verts = 0u32;
        let mut faces = 0u32;
        for slot in object
            .levels
            .iter()
            .take(object.num_lods as usize)
            .flatten()
        {
            let level = self.mesh_level(*slot)?;
            verts = verts.wrapping_add(level.num_vertices);
            let mut count = 0u32;
            if let Some(head) = level.fgroups {
                for group in self.chain(head)? {
                    count = count.wrapping_add(self.face_group(group)?.num_faces);
                }
            }
            faces = faces.wrapping_add(count);
        }
        Ok(I3dMeshStats {
            size: 0x6c,
            num_vertices: verts,
            vertex_bytes: verts.wrapping_mul(32),
            num_faces: faces,
            face_bytes: faces.wrapping_mul(6),
        })
    }
    /// G1-join note: the per-group body is the ported `detach_face_group_material`
    /// in this same module (RVA 0x30860); the call shape (per-group i32 result,
    /// release-then-store order) is already final.
    /// LS3DF.dll SHA-256 e211c85009440d6c032f2074d79184f074a9a046574648745c2594b4cef178a6, RVA 0x31700.
    /// Upstream working name I3D_mesh_object::DetachMaterials (mafia-re I3d_mesh.cpp:509-521).
    /// Full ten-slot loop (EBX 0..10, Ghidra +0x31731-38), null-level skip, per
    /// group head→tail DetachMaterial vcall +0x18 with JL error exit (+0x31728);
    /// first negative aborts and is returned, prefix retained. No failure words
    /// of its own. Success is I3D_OK (0).
    pub fn detach_mesh_materials<B: VisualResourceBackend + ?Sized>(
        &mut self,
        key: MeshObjectKey,
        backend: &mut B,
    ) -> Result<i32, VisualResourceOperationError<B::Error>> {
        self.available()?;
        let slots = self.mesh_object(key)?.levels;
        let result = (|| {
            for slot in slots.into_iter().flatten() {
                if let Some(head) = self.mesh_level(slot)?.fgroups {
                    for group in self.chain(head)? {
                        let r = self.detach_face_group_material(group, backend)?;
                        if r < 0 {
                            return Ok::<_, VisualResourceOperationError<B::Error>>(r);
                        }
                    }
                }
            }
            Ok(0)
        })();
        if result.is_err() {
            self.poisoned = true;
        }
        result
    }
    /// Per-level content copy inside mesh Duplicate315e0: full record
    /// duplicate (scalars + vertex count/bbox + per-group deep copy) via
    /// duplicate_mesh_level (RVA 0x31000). Manager block allocation stays a
    /// loader contract (levels carry bufferless records here; the managed
    /// allocate_level_vertices owns the block).
    /// LS3DF.dll SHA-256 e211c85009440d6c032f2074d79184f074a9a046574648745c2594b4cef178a6, RVA 0x315e0.
    /// Upstream working name I3D_mesh_object::Duplicate (mafia-re I3d_mesh.cpp:471-505).
    /// Order-exact: self-copy no-op (CMP/JZ +0x315ec); release ALL ten slots then
    /// num_lods=0/null clear (clear_duplicate_mesh); null source resets bounds
    /// plus u/v ofs (reset_empty_mesh_bounds; env ofs untouched per listing
    /// writes at duplicate-offset 0x48-63); else ascending per-slot CreateMeshLevel (OOM words !!
    /// Out of memory  I3D_mesh_object::Duplicate() + I3DERR_OUTOFMEM 0x80000002),
    /// level Duplicate (backend failures propagate as Err with the installed
    /// prefix retained; the created level is left unowned as natively leaked),
    /// SetLOD (re-runs bound update per slot) + Release.
    /// A set_lod failure after a successful level duplicate likewise strands
    /// the fresh level live-but-unowned on the (possibly poisoned) arena, as
    /// does a release failure after a successful install; all strandings are
    /// host-visible for inspection, never replayed.
    /// Host guards (create_mesh_level/available) have no native branch; the
    /// per-level content copy is full (duplicate_mesh_level: scalars, vertex
    /// count/bbox, per-group deep copy) with manager allocation as loader contract.
    pub fn duplicate_mesh_object<B: VisualResourceBackend + ?Sized>(
        &mut self,
        destination: MeshObjectKey,
        source: Option<MeshObjectKey>,
        backend: &mut B,
    ) -> Result<i32, VisualResourceOperationError<B::Error>> {
        self.available()?;
        self.mesh_object(destination)?;
        if let Some(source) = source {
            self.mesh_object(source)?;
        }
        if Some(destination) == source {
            return Ok(0);
        }
        self.clear_duplicate_mesh(destination, backend)?;
        let Some(source) = source else {
            self.reset_empty_mesh_bounds(destination)?;
            return Ok(0);
        };
        let slots = self.mesh_object(source)?.levels;
        for (index, slot) in slots.into_iter().enumerate() {
            let Some(level) = slot else { continue };
            let fresh = self.create_mesh_level()?;
            self.duplicate_mesh_level(fresh, Some(level), backend)?;
            self.set_lod(destination, Some(fresh), index as u32, backend)?;
            self.release_mesh_level(fresh, backend)?;
        }
        Ok(0)
    }
}

impl VisualResources {
    /// Scalar stores at LOD Duplicate31000, before vertex and group copying.
    /// This narrow hook does not duplicate any resource reference or allocation.
    pub fn copy_mesh_level_scalar_fields(
        &mut self,
        destination: MeshLevelKey,
        source: MeshLevelKey,
    ) -> Result<(), VisualResourceError> {
        self.available()?;
        let flags = self.mesh_level(source)?.mesh_flags;
        self.mesh_level_mut(destination)?.mesh_flags = flags;
        let env = self.mesh_level(source)?.env_scale;
        self.mesh_level_mut(destination)?.env_scale = env;
        let distance = self.mesh_level(source)?.lod_dist;
        self.mesh_level_mut(destination)?.lod_dist = distance;
        Ok(())
    }
    /// Constructor bounds reset after Mesh Duplicate315e0 clears all slots.
    pub fn reset_empty_mesh_bounds(
        &mut self,
        mesh: MeshObjectKey,
    ) -> Result<(), VisualResourceError> {
        self.available()?;
        let record = self.mesh_object_mut(mesh)?;
        if record.levels.iter().any(Option::is_some) {
            return Err(VisualResourceError::InvalidFaceGroupChain);
        }
        record.num_lods = 0;
        record.bounds = MeshBoundVolume::CONSTRUCTOR;
        record.u_ofs = 0.;
        record.v_ofs = 0.;
        record.bounds_available = true;
        Ok(())
    }
}

impl VisualResources {
    /// Duplicate315e0 releases all ten slots before clearing the array. Bounds
    /// remain untouched for a nonnull source until the subsequent SetLOD calls.
    pub fn clear_duplicate_mesh<B: VisualResourceBackend + ?Sized>(
        &mut self,
        mesh: MeshObjectKey,
        backend: &mut B,
    ) -> Result<(), VisualResourceOperationError<B::Error>> {
        self.available()?;
        let slots = self.mesh_object(mesh)?.levels;
        let result = (|| {
            for level in slots.into_iter().flatten() {
                self.release_mesh_level_reference(level, None, backend)?;
            }
            let r = self.mesh_object_mut(mesh)?;
            r.num_lods = 0;
            r.levels = [None; 10];
            Ok(())
        })();
        if result.is_err() {
            self.poisoned = true;
        }
        result
    }
    /// I3D_anim_material::Duplicate releases old frame arrays in reverse,
    /// calls the base scalar/texture copy, then retains each source frame in
    /// forward order. The destination's current texture fields alias frame0.
    /// crate-visible (not public): external callers reach it through
    /// copy_material's animated-destination dispatch, mirroring the native
    /// virtual Duplicate call; direct callers can only live in-crate.
    pub(crate) fn duplicate_animated_material<B: VisualResourceBackend + ?Sized>(
        &mut self,
        destination: MaterialKey,
        source: MaterialKey,
        backend: &mut B,
    ) -> Result<i32, VisualResourceOperationError<B::Error>> {
        self.available()?;
        if destination == source || self.material(destination)?.animation.is_none() {
            return Err(VisualResourceError::AnimatedMaterialRequiresDerivedCopy.into());
        }
        // Source snapshot before mutating callbacks: destination and source
        // are distinct records here (self-copy is rejected above), and the
        // backend contract forbids synchronous arena mutation, so the cloned
        // scalars/aliases cannot go stale mid-call. Plain Duplicate instead
        // re-reads live per setter; both shapes preserve effect order.
        let source_material = self.material(source)?;
        let source_flags = source_material.flags;
        let source_alpha = source_material.alpha;
        let source_ambient = source_material.ambient;
        let source_diffuse = source_material.diffuse;
        let source_emissive = source_material.emissive;
        let source_env_alpha = source_material.env_alpha;
        let source_texture = source_material.texture;
        let source_env_texture = source_material.env_texture;
        let source_animation = source_material.animation.clone();
        let result = (|| {
            let old_color_count = self
                .material(destination)?
                .animation
                .as_ref()
                .ok_or(VisualResourceError::AnimatedMaterialRequiresDerivedCopy)?
                .textures
                .len();
            for index in (0..old_color_count).rev() {
                let texture = self
                    .material(destination)?
                    .animation
                    .as_ref()
                    .ok_or(VisualResourceError::AnimatedMaterialRequiresDerivedCopy)?
                    .textures[index];
                if let Some(texture) = texture {
                    self.backend(backend.release_texture(texture))?;
                }
            }
            {
                let material = self.material_mut(destination)?;
                let Some(animation) = material.animation.as_mut() else {
                    return Err(VisualResourceError::AnimatedMaterialRequiresDerivedCopy.into());
                };
                animation.textures.clear();
                material.texture = None;
            }
            let old_env_count = self
                .material(destination)?
                .animation
                .as_ref()
                .ok_or(VisualResourceError::AnimatedMaterialRequiresDerivedCopy)?
                .env_textures
                .len();
            for index in (0..old_env_count).rev() {
                let texture = self
                    .material(destination)?
                    .animation
                    .as_ref()
                    .ok_or(VisualResourceError::AnimatedMaterialRequiresDerivedCopy)?
                    .env_textures[index];
                if let Some(texture) = texture {
                    self.backend(backend.release_texture(texture))?;
                }
            }
            {
                let material = self.material_mut(destination)?;
                let Some(animation) = material.animation.as_mut() else {
                    return Err(VisualResourceError::AnimatedMaterialRequiresDerivedCopy.into());
                };
                animation.env_textures.clear();
                material.env_texture = None;
            }
            {
                let material = self.material_mut(destination)?;
                material.animation = None;
                material.texture = None;
                material.env_texture = None;
                material.flags = source_flags & !0x0400_0000;
                material.alpha = source_alpha;
                material.ambient = source_ambient;
                material.diffuse = source_diffuse;
                material.emissive = source_emissive;
                material.env_alpha = source_env_alpha;
            }
            self.set_texture(destination, source_texture, backend)?;
            self.set_env_texture(destination, source_env_texture, backend)?;
            if let Some(source_frames) = source_animation {
                // Base Duplicate held temporary current-frame refs. The
                // derived copy releases them before retaining the frame arrays.
                if let Some(texture) = source_texture {
                    self.backend(backend.release_texture(texture))?;
                }
                if let Some(texture) = source_env_texture {
                    self.backend(backend.release_texture(texture))?;
                }
                let mut target_frames = source_frames.clone();
                target_frames.textures.clear();
                target_frames.env_textures.clear();
                target_frames.frame = 0;
                target_frames.env_frame = 0;
                target_frames.elapsed = 0;
                target_frames.env_elapsed = 0;
                target_frames.last_time = self.material_driver_time;
                target_frames.env_last_time = self.material_driver_time;
                target_frames.configured = true;
                let material = self.material_mut(destination)?;
                material.texture = None;
                material.env_texture = None;
                material.flags |= 0x0400_0000;
                material.animation = Some(target_frames);
                for texture in source_frames.textures {
                    self.append_loaded_animated_frame(destination, texture, false, backend)?;
                }
                for texture in source_frames.env_textures {
                    self.append_loaded_animated_frame(destination, texture, true, backend)?;
                }
                self.finish_loaded_animated_material(destination)?;
            } else {
                let time = self.material_driver_time;
                let material = self.material_mut(destination)?;
                material.animation = Some(AnimatedMaterialFrames {
                    textures: vec![source_texture],
                    env_textures: vec![source_env_texture],
                    frame: 0,
                    env_frame: 0,
                    loop_frame: 0,
                    frame_delay: 0,
                    env_loop_frame: 0,
                    env_frame_delay: 0,
                    elapsed: 0,
                    last_time: time,
                    env_elapsed: 0,
                    env_last_time: time,
                    configured: true,
                });
            }
            Ok(0)
        })();
        if result.is_err() {
            self.poisoned = true;
        }
        result
    }

    /// Material Copy2b0b0. Raw scalar setters preserve NaNs and signed zeros;
    /// texture setters supply the actual release/retain and flag effects.
    pub fn copy_material<B: VisualResourceBackend + ?Sized>(
        &mut self,
        destination: MaterialKey,
        source: Option<MaterialKey>,
        backend: &mut B,
    ) -> Result<i32, VisualResourceOperationError<B::Error>> {
        self.available()?;
        self.material(destination)?;
        let Some(source) = source else {
            return Ok(0x80000007u32 as i32);
        };
        if self.material(destination)?.animation.is_some() {
            return self.duplicate_animated_material(destination, source, backend);
        }
        if self.material(source)?.animation.is_some() {
            return Err(VisualResourceError::AnimatedMaterialRequiresDerivedCopy.into());
        }
        let flags = self.material(source)?.flags & 0xfbffffff;
        self.material_mut(destination)?.flags = flags;
        let value = self.material(source)?.alpha;
        self.material_mut(destination)?.alpha = value;
        let value = self.material(source)?.ambient;
        self.material_mut(destination)?.ambient = value;
        let value = self.material(source)?.diffuse;
        self.material_mut(destination)?.diffuse = value;
        let value = self.material(source)?.emissive;
        self.material_mut(destination)?.emissive = value;
        let value = self.material(source)?.env_alpha;
        self.material_mut(destination)?.env_alpha = value;
        let texture = self.material(source)?.texture;
        self.set_texture(destination, texture, backend)?;
        let texture = self.material(source)?.env_texture;
        self.set_env_texture(destination, texture, backend)?;
        Ok(0)
    }
}

impl VisualResources {
    pub fn lookup_mesh(&self, slot: u32) -> Result<MeshObjectKey, VisualResourceError> {
        let key = MeshObjectKey {
            arena: self.identity,
            slot,
        };
        self.mesh_object(key)?;
        Ok(key)
    }
    pub fn lookup_lod(&self, slot: u32) -> Result<MeshLevelKey, VisualResourceError> {
        let key = MeshLevelKey {
            arena: self.identity,
            slot,
        };
        self.mesh_level(key)?;
        Ok(key)
    }
    pub fn lookup_face_group(&self, slot: u32) -> Result<FaceGroupKey, VisualResourceError> {
        let key = FaceGroupKey {
            arena: self.identity,
            slot,
        };
        self.face_group(key)?;
        Ok(key)
    }
    pub fn lookup_material(&self, slot: u32) -> Result<MaterialKey, VisualResourceError> {
        let key = MaterialKey {
            arena: self.identity,
            slot,
        };
        self.material(key)?;
        Ok(key)
    }
}

/// Upstream working name I3D_mesh_stats (mafia-re I3d_mesh.cpp:328,541),
/// not an evidenced original symbol. All words are u32; accumulation and
/// scaling wrap exactly as the native 32-bit ADD/SHL/LEA sequence
/// (GetStats311e0 / GetStats317a0).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct I3dMeshStats {
    pub size: u32,
    pub num_vertices: u32,
    pub vertex_bytes: u32,
    pub num_faces: u32,
    pub face_bytes: u32,
}
impl VisualResources {
    /// Reached AddFGroup31220 branch with the original append argument set.
    /// Material-derived flags/scale precede linking; a numeric exclusion keeps
    /// those completed stores and leaves the new group unattached.
    pub fn append_duplicate_group(
        &mut self,
        level: MeshLevelKey,
        group: FaceGroupKey,
    ) -> Result<(), VisualResourceError> {
        self.available()?;
        let new = self.face_group(group)?;
        if new.owner.is_some() || new.next.is_some() {
            return Err(VisualResourceError::FaceGroupOwned(group));
        }
        let flags = new
            .material
            .map(|key| self.material(key).map(|m| m.flags))
            .transpose()?;
        let count = self
            .mesh_level(level)?
            .num_fgroups
            .checked_add(1)
            .ok_or(VisualResourceError::IdentityOverflow)?;
        if let Some(flags) = flags {
            if flags & 0x40000 != 0 {
                self.mesh_level_mut(level)?.mesh_flags |= 0x10;
            }
            if flags & 0x8000000 != 0 {
                self.mesh_level_mut(level)?.mesh_flags |= 0x20;
            }
            if flags & 0x80000 != 0 {
                let r = self.mesh_level_mut(level)?;
                r.mesh_flags = ((r.mesh_flags | 8) & !7) | ((flags >> 12) & 7);
                let scale = f32::from_bits(0x403504f3) / (flags & 255) as f32;
                if !(scale == 0. || scale.is_normal()) {
                    self.poisoned = true;
                    return Err(VisualResourceError::MeshBounds(
                        MeshBoundsError::NumericDomain("LOD environment scale"),
                    ));
                }
                self.mesh_level_mut(level)?.env_scale = scale;
            }
        }
        if let Some(head) = self.mesh_level(level)?.fgroups {
            let tail = *self
                .chain(head)?
                .last()
                .ok_or(VisualResourceError::InvalidFaceGroupChain)?;
            self.face_group_mut(tail)?.next = Some(group);
            self.face_group_mut(group)?.owner = Some(FaceGroupOwner::Next(tail));
        } else {
            self.mesh_level_mut(level)?.fgroups = Some(group);
            self.face_group_mut(group)?.owner = Some(FaceGroupOwner::MeshLevel(level));
        }
        self.mesh_level_mut(level)?.num_fgroups = count;
        Ok(())
    }
    /// LS3DF.dll SHA-256 e211c85009440d6c032f2074d79184f074a9a046574648745c2594b4cef178a6,
    /// RVA 0x31180. Upstream working name I3D_mesh_level::GetFGroup
    /// (mafia-re I3d_mesh.cpp:304-314), not an evidenced original symbol.
    /// Signed index: negatives take the same invalid-index path as the
    /// original's unsigned compare. The chain walk trusts num_fgroups.
    /// Native logs `!! Invalid index:%d > FaceGroupCount:%d )` (note the
    /// typo) and returns NULL; the host returns Ok(None). Read-only: no
    /// poison gate (pure reads stay available, same rule as get_lod).
    pub fn face_group_at(
        &self,
        level: MeshLevelKey,
        index: i32,
    ) -> Result<Option<FaceGroupKey>, VisualResourceError> {
        let level_state = self.mesh_level(level)?;
        if index < 0 || (index as u32) >= level_state.num_fgroups {
            return Ok(None);
        }
        let mut at = level_state.fgroups;
        for _ in 0..index {
            at = self
                .face_group(at.ok_or(VisualResourceError::InvalidFaceGroupChain)?)?
                .next;
        }
        Ok(at)
    }
    /// LS3DF.dll SHA-256 e211c85009440d6c032f2074d79184f074a9a046574648745c2594b4cef178a6,
    /// RVA 0x311c0. Upstream working name I3D_mesh_level::NumFaces
    /// (mafia-re I3d_mesh.cpp:318-324), not an evidenced original symbol.
    /// Sums num_faces over the group chain with u32 wrapping_add, exactly as
    /// the native 32-bit ADD sequence (same policy as mesh_object_stats and
    /// mesh_level_stats: native wraps, so the host wraps).
    pub fn count_mesh_level_faces(&self, level: MeshLevelKey) -> Result<u32, VisualResourceError> {
        let mut total = 0u32;
        if let Some(head) = self.mesh_level(level)?.fgroups {
            for group in self.chain(head)? {
                total = total.wrapping_add(self.face_group(group)?.num_faces);
            }
        }
        Ok(total)
    }
    /// LS3DF.dll SHA-256 e211c85009440d6c032f2074d79184f074a9a046574648745c2594b4cef178a6,
    /// RVA 0x311e0. Upstream working name I3D_mesh_level::GetStats
    /// (mafia-re I3d_mesh.cpp:328-337), not an evidenced original symbol.
    /// Word map: size 0x44 (sizeof level), num_vertices, vertex_bytes =
    /// num<<5 (sizeof I3D_vertex 32), num_faces via the group chain,
    /// face_bytes = faces*6 (sizeof I3D_triface 6 = 3 u16 indices).
    /// Accumulation and scaling use wrapping_add/wrapping_mul, exactly as
    /// the native 32-bit sequence (same policy as mesh_object_stats).
    pub fn mesh_level_stats(
        &self,
        level: MeshLevelKey,
    ) -> Result<I3dMeshStats, VisualResourceError> {
        let state = self.mesh_level(level)?;
        let mut faces = 0u32;
        if let Some(head) = state.fgroups {
            for group in self.chain(head)? {
                faces = faces.wrapping_add(self.face_group(group)?.num_faces);
            }
        }
        let verts = state.num_vertices;
        Ok(I3dMeshStats {
            size: 0x44,
            num_vertices: verts,
            vertex_bytes: verts.wrapping_mul(32),
            num_faces: faces,
            face_bytes: faces.wrapping_mul(6),
        })
    }
    /// LS3DF.dll SHA-256 e211c85009440d6c032f2074d79184f074a9a046574648745c2594b4cef178a6,
    /// RVA 0x31220. Upstream working name I3D_mesh_level::AddFGroup
    /// (mafia-re I3d_mesh.cpp:341-376), not an evidenced original symbol.
    /// Shares the material prologue (flags/scale stores) with
    /// `append_duplicate_group` and adds the `last=false` prepend branch
    /// plus the range/alpha gate: append iff the material is translucent
    /// (flags > 0x1000_0000 or alpha < 1.0) or `last` is set, else prepend
    /// (old head retagged to Next(new)). NaN policy: ordered comparisons
    /// reproduce FCOMP — a NaN alpha is unordered, so it prepends unless
    /// `last`. The existing NumericDomain guard on env_scale is host policy
    /// (native stores the x87 result unchecked — 1-ulp/div-by-zero
    /// divergence recorded OPEN). Like `append_duplicate_group`, a numeric
    /// exclusion retains the completed prologue flag stores and leaves the
    /// group unattached with the count unchanged.
    pub fn add_mesh_level_group(
        &mut self,
        level: MeshLevelKey,
        group: FaceGroupKey,
        last: bool,
    ) -> Result<(), VisualResourceError> {
        self.available()?;
        let new = self.face_group(group)?;
        if new.owner.is_some() || new.next.is_some() {
            return Err(VisualResourceError::FaceGroupOwned(group));
        }
        let flags = new
            .material
            .map(|key| self.material(key).map(|m| (m.flags, m.alpha)))
            .transpose()?;
        let count = self
            .mesh_level(level)?
            .num_fgroups
            .checked_add(1)
            .ok_or(VisualResourceError::IdentityOverflow)?;
        if let Some((flags, _alpha)) = flags {
            if flags & 0x40000 != 0 {
                self.mesh_level_mut(level)?.mesh_flags |= 0x10;
            }
            if flags & 0x8000000 != 0 {
                self.mesh_level_mut(level)?.mesh_flags |= 0x20;
            }
            if flags & 0x80000 != 0 {
                let r = self.mesh_level_mut(level)?;
                r.mesh_flags = ((r.mesh_flags | 8) & !7) | ((flags >> 12) & 7);
                let scale = f32::from_bits(0x403504f3) / (flags & 255) as f32;
                if !(scale == 0. || scale.is_normal()) {
                    self.poisoned = true;
                    return Err(VisualResourceError::MeshBounds(
                        MeshBoundsError::NumericDomain("LOD environment scale"),
                    ));
                }
                self.mesh_level_mut(level)?.env_scale = scale;
            }
        }
        let append = flags.is_some_and(|(f, a)| f > 0x1000_0000 || a < 1.0) || last;
        if let Some(head) = self.mesh_level(level)?.fgroups {
            if append {
                let tail = *self
                    .chain(head)?
                    .last()
                    .ok_or(VisualResourceError::InvalidFaceGroupChain)?;
                self.face_group_mut(tail)?.next = Some(group);
                self.face_group_mut(group)?.owner = Some(FaceGroupOwner::Next(tail));
            } else {
                self.face_group_mut(group)?.next = Some(head);
                self.face_group_mut(group)?.owner = Some(FaceGroupOwner::MeshLevel(level));
                self.face_group_mut(head)?.owner = Some(FaceGroupOwner::Next(group));
                self.mesh_level_mut(level)?.fgroups = Some(group);
            }
        } else {
            self.mesh_level_mut(level)?.fgroups = Some(group);
            self.face_group_mut(group)?.owner = Some(FaceGroupOwner::MeshLevel(level));
        }
        self.mesh_level_mut(level)?.num_fgroups = count;
        Ok(())
    }
    /// LS3DF.dll SHA-256 e211c85009440d6c032f2074d79184f074a9a046574648745c2594b4cef178a6,
    /// RVA 0x30b40. Upstream working name I3D_mesh_level::SetVertexMesh
    /// (mafia-re I3d_mesh.cpp:182-203), not an evidenced original symbol.
    /// Order-exact record half: m_Free old block (backend free_vertex_block),
    /// zero vb head, null verts -> num 0 + Invalidate + I3D_OK; else byte-count
    /// check (num*32, host admission; native trusts the count), num store,
    /// UpdateBBox tail, I3D_OK. The native m_Alloc(0x112/0x10/0x20) manager
    /// allocation and rep-movs byte copy are loader contracts (managed
    /// allocate_level_vertices owns the block; the bbox recompute consumes the
    /// same caller bytes) — this method stores the count and bbox only.
    /// OOM word (!! Out of memory    I3D_mesh_level::SetVertexMesh() +
    /// ErrorHandler(0x80000002,3,NULL)) is evidenced in comments; the host maps
    /// allocation failures to Err + poison via backend(). Always I3D_OK (0) here.
    pub fn set_mesh_level_vertices<B: VisualResourceBackend + ?Sized>(
        &mut self,
        level: MeshLevelKey,
        verts: Option<&[u8]>,
        num: u32,
        backend: &mut B,
    ) -> Result<i32, VisualResourceOperationError<B::Error>> {
        self.available()?;
        if num > i32::MAX as u32 {
            return Err(VisualResourceError::InvalidExternalIdentity.into());
        }
        if let Some(bytes) = verts {
            let expected = (num as usize).checked_mul(32).ok_or_else(|| {
                VisualResourceOperationError::<B::Error>::Resource(
                    VisualResourceError::InvalidExternalIdentity,
                )
            })?;
            if bytes.len() != expected {
                return Err(VisualResourceError::InvalidVertexStorage.into());
            }
        }
        let block = self.mesh_level(level)?.vertex_buffer;
        self.backend(backend.free_vertex_block(level, block))?;
        let current = self.mesh_level_mut(level)?;
        current.vertex_buffer = CompleteVertexBuffer::default();
        current.num_vertices = 0;
        current.bbox = Self::INVALID_MESH_BOUNDS;
        let Some(bytes) = verts else {
            return Ok(0);
        };
        self.mesh_level_mut(level)?.num_vertices = num;
        self.update_mesh_level_bbox_from_bytes(level, bytes, 32)
            .map_err(VisualResourceOperationError::Resource)?;
        Ok(0)
    }
    /// LS3DF.dll SHA-256 e211c85009440d6c032f2074d79184f074a9a046574648745c2594b4cef178a6,
    /// RVA 0x30d00. Upstream working name I3D_mesh_level::CreateVertexMesh
    /// (mafia-re I3d_mesh.cpp:207-226), not an evidenced original symbol.
    /// Same free+zero prologue as SetVertexMesh; num==0 stores num 0 plus
    /// Invalidate and reports unlocked (false), else stores num and reports
    /// locked (true). The native tail returns the acquired Lock pointer
    /// (locked plus stride*base); the host projects the pointer to bool
    /// (documented pointer-to-bool projection).
    /// Native does NOT call UpdateBBox here, so bbox is untouched. Manager
    /// allocation + old-lock release + slot registry are loader/manager
    /// contracts (see allocate_level_vertices / lock_level_vertices).
    pub fn create_mesh_level_vertices<B: VisualResourceBackend + ?Sized>(
        &mut self,
        level: MeshLevelKey,
        num: u32,
        backend: &mut B,
    ) -> Result<bool, VisualResourceOperationError<B::Error>> {
        self.available()?;
        if num > i32::MAX as u32 {
            return Err(VisualResourceError::InvalidExternalIdentity.into());
        }
        let block = self.mesh_level(level)?.vertex_buffer;
        self.backend(backend.free_vertex_block(level, block))?;
        let current = self.mesh_level_mut(level)?;
        current.vertex_buffer = CompleteVertexBuffer::default();
        current.num_vertices = 0;
        if num == 0 {
            current.bbox = Self::INVALID_MESH_BOUNDS;
            return Ok(false);
        }
        self.mesh_level_mut(level)?.num_vertices = num;
        Ok(true)
    }
    /// LS3DF.dll SHA-256 e211c85009440d6c032f2074d79184f074a9a046574648745c2594b4cef178a6,
    /// RVA 0x31000. Upstream working name I3D_mesh_level::Duplicate
    /// (mafia-re I3d_mesh.cpp:264-300), not an evidenced original symbol.
    /// Order-exact: self-assign -> 0; destroy old fgroups chain + m_Free +
    /// zero vb; null src -> head NULL, num 0, ngroups 0, Invalidate,
    /// lod_dist 0, return 0; else scalars-first (mesh_flags/env_scale/lod_dist),
    /// vertex count + bbox verbatim (record equivalent of the
    /// SetVertexMesh(Lock(src), num) + fail-prefix step; manager block copy is
    /// a loader contract), per-group new + Duplicate + AddFGroup(last=true),
    /// return 0. A group failure destroys the partial group (native frees it)
    /// and propagates with the appended prefix retained; the destroy is
    /// best-effort — a no-op when the failure already poisoned the arena
    /// (destroy_face_group gates on available()), in which case the partial
    /// group strands live-but-unowned, host-visible, never replayed. Follows
    /// the copy_material word-return + poison discipline.
    pub fn duplicate_mesh_level<B: VisualResourceBackend + ?Sized>(
        &mut self,
        destination: MeshLevelKey,
        source: Option<MeshLevelKey>,
        backend: &mut B,
    ) -> Result<i32, VisualResourceOperationError<B::Error>> {
        self.available()?;
        self.mesh_level(destination)?;
        if let Some(source) = source {
            self.mesh_level(source)?;
        }
        if Some(destination) == source {
            return Ok(0);
        }
        if let Some(head) = self.mesh_level(destination)?.fgroups {
            let chain = self.chain(head)?;
            self.destroy_chain(&chain, backend)?;
        }
        let block = self.mesh_level(destination)?.vertex_buffer;
        self.backend(backend.free_vertex_block(destination, block))?;
        let current = self.mesh_level_mut(destination)?;
        current.vertex_buffer = CompleteVertexBuffer::default();
        current.num_vertices = 0;
        current.fgroups = None;
        current.num_fgroups = 0;
        current.bbox = Self::INVALID_MESH_BOUNDS;
        current.lod_dist = 0.0;
        let Some(source) = source else {
            return Ok(0);
        };
        self.copy_mesh_level_scalar_fields(destination, source)?;
        let (num, bbox) = {
            let src = self.mesh_level(source)?;
            (src.num_vertices, src.bbox)
        };
        self.mesh_level_mut(destination)?.num_vertices = num;
        self.mesh_level_mut(destination)?.bbox = bbox;
        let groups = if let Some(head) = self.mesh_level(source)?.fgroups {
            self.chain(head)?
        } else {
            Vec::new()
        };
        for group in groups {
            let fresh = self.create_face_group()?;
            if let Err(error) = self.duplicate_face_group(fresh, group, backend) {
                let _ = self.destroy_face_group(fresh, backend);
                return Err(error);
            }
            self.add_mesh_level_group(destination, fresh, true)?;
        }
        Ok(0)
    }
}

impl VisualResources {
    /// Host admission of the serialized scalar block read by Load2bd50. Raw
    /// flags precede the original contiguous ambient/diffuse/emissive/alpha
    /// fields; env-alpha exists only when serialized flag0x80000 is present.
    /// Native texture-load flag derivation remains a separate backend contract.
    pub fn install_loaded_material_scalars(
        &mut self,
        key: MaterialKey,
        source: &lhr_assets::Material,
        flags: u32,
    ) -> Result<(), VisualResourceError> {
        self.available()?;
        let material = self.material_mut(key)?;
        if material.animation.is_some() != source.animation.is_some() {
            return Err(VisualResourceError::InvalidExternalIdentity);
        }
        material.flags = flags;
        material.ambient = source.ambient;
        material.diffuse = source.diffuse;
        material.emissive = source.emission;
        material.alpha = source.opacity;
        if source.flags & 0x80000 != 0 {
            material.env_alpha = source
                .reflection
                .ok_or(VisualResourceError::InvalidExternalIdentity)?;
        }
        Ok(())
    }
}

impl VisualResources {
    pub fn install_loaded_lod_distance(
        &mut self,
        level: MeshLevelKey,
        distance: f32,
    ) -> Result<(), VisualResourceError> {
        self.available()?;
        self.mesh_level_mut(level)?.lod_dist = distance;
        Ok(())
    }
}

impl VisualResources {
    /// Fresh loaded-material slot admission. Native Load receives references
    /// directly from the cache; it does not call SetTexture or SetEnvTexture.
    pub fn adopt_loaded_material_texture<B: VisualResourceBackend + ?Sized>(
        &mut self,
        key: MaterialKey,
        texture: Option<TextureKey>,
        environment: bool,
        backend: &mut B,
    ) -> Result<(), VisualResourceOperationError<B::Error>> {
        self.available()?;
        let current = self.material(key)?;
        if current.animation.is_some() {
            return Err(VisualResourceError::AnimatedMaterialRequiresDerivedCopy.into());
        }
        if (if environment {
            current.env_texture
        } else {
            current.texture
        })
        .is_some()
        {
            return Err(VisualResourceError::StorageAlreadyInstalled.into());
        }
        if let Some(texture) = texture {
            self.backend(backend.retain_texture(texture))?;
        }
        if environment {
            self.material_mut(key)?.env_texture = texture;
        } else {
            self.material_mut(key)?.texture = texture;
        }
        Ok(())
    }
}

impl VisualResources {
    /// LoadImage replaces the color constructor null slot when either color
    /// or alpha name is present. Timing words are retained; driver-time
    /// updates are separate.
    pub fn configure_loaded_animated_material(
        &mut self,
        key: MaterialKey,
        source: &lhr_assets::Material,
    ) -> Result<(), VisualResourceError> {
        self.available()?;
        let timing = source
            .animation
            .as_ref()
            .ok_or(VisualResourceError::InvalidExternalIdentity)?;
        let material = self.material_mut(key)?;
        let frames = material
            .animation
            .as_mut()
            .ok_or(VisualResourceError::InvalidExternalIdentity)?;
        if frames.configured {
            return Err(VisualResourceError::StorageAlreadyInstalled);
        }
        frames.loop_frame = timing.loop_frame;
        frames.frame_delay = timing.frame_delay;
        frames.env_loop_frame = timing.env_loop_frame;
        frames.env_frame_delay = timing.env_frame_delay;
        if !source.texture.is_empty()
            || source
                .alpha_texture
                .as_ref()
                .is_some_and(|name| !name.is_empty())
        {
            frames.textures.clear();
        }
        if source.environment_texture.is_some() {
            frames.env_textures.clear();
        }
        frames.configured = true;
        Ok(())
    }
    /// One CreateITexture result, including a native null frame on an image
    /// failure. Retain precedes publication; the caller releases its cache ref.
    pub fn append_loaded_animated_frame<B: VisualResourceBackend + ?Sized>(
        &mut self,
        key: MaterialKey,
        texture: Option<TextureKey>,
        environment: bool,
        backend: &mut B,
    ) -> Result<(), VisualResourceOperationError<B::Error>> {
        self.available()?;
        let frames = self
            .material_mut(key)?
            .animation
            .as_mut()
            .ok_or(VisualResourceError::InvalidExternalIdentity)?;
        if !frames.configured {
            return Err(VisualResourceError::InvalidExternalIdentity.into());
        }
        let list = if environment {
            &mut frames.env_textures
        } else {
            &mut frames.textures
        };
        list.try_reserve(1)
            .map_err(|_| VisualResourceError::HostAllocation)?;
        let first = list.is_empty();
        if let Some(texture) = texture {
            self.backend(backend.retain_texture(texture))?;
        }
        let material = self.material_mut(key)?;
        let Some(frames) = material.animation.as_mut() else {
            return Err(VisualResourceError::InvalidExternalIdentity.into());
        };
        if environment {
            frames.env_textures.push(texture);
            if first {
                material.env_texture = texture;
            }
        } else {
            frames.textures.push(texture);
            if first {
                material.texture = texture;
            }
        }
        Ok(())
    }
    /// SetCurrentFrame(-1) and SetEnvCurrentFrame(-1) at LoadImage end.
    pub fn finish_loaded_animated_material(
        &mut self,
        key: MaterialKey,
    ) -> Result<(), VisualResourceError> {
        self.available()?;
        let time = self.material_driver_time;
        let material = self.material_mut(key)?;
        let frames = material
            .animation
            .as_mut()
            .ok_or(VisualResourceError::InvalidExternalIdentity)?;
        if !frames.configured || frames.textures.is_empty() || frames.env_textures.is_empty() {
            return Err(VisualResourceError::InvalidExternalIdentity);
        }
        frames.frame = 0;
        frames.env_frame = 0;
        frames.last_time = time;
        frames.env_last_time = time;
        material.texture = frames.textures[0];
        material.env_texture = frames.env_textures[0];
        Ok(())
    }
}

impl VisualResources {
    pub fn clear_mesh_level_environment(
        &mut self,
        level: MeshLevelKey,
    ) -> Result<(), VisualResourceError> {
        self.available()?;
        self.mesh_level_mut(level)?.mesh_flags &= !8;
        Ok(())
    }
}

#[cfg(test)]
#[path = "visual_resources_inline_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "visual_resources_driver_factory_pinning_tests.rs"]
mod driver_factory_pinning;

#[cfg(test)]
#[path = "visual_resources_material_flag_getters_rva_tests.rs"]
mod material_flag_getters_rva_tests;
