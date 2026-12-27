//! Owned model/frame materialization for the validated mesh, dummy and joint subset.
//! Singlemesh admission retains binding fields and requires a separate checked
//! pose snapshot and populated-definition bounds before rendering.
//! LS3DF RVAs 0x33680/0x33720/0x33500 define model ownership; 0x603e0
//! transfers loaded frames in file order, including a successfully loaded prefix
//! before an error. Persistent parsed Close/reopen keeps root identity and uses
//! nonreused tombstones for destroyed model/dummy/joint/Target objects. Visual
//! resources can now own concrete CPU geometry/images through the original
//! plain object/resource teardown. Shared-arena static file intake composes
//! close-first loading, fresh/shared filename descriptors and model prefixes.
//! Loader callbacks/animation failure paths and GPU resource creation remain
//! separate; the actual Installation adapter is not a full native LoadImage.
#[path = "scene_world_intake.rs"]
mod scene_world_intake;
pub use scene_world_intake::{
    CpuSceneWorldError, CpuSceneWorldFailure, CpuSceneWorldPhase, CpuSceneWorldProgress,
};
#[path = "model_billboard.rs"]
pub(crate) mod billboard;
#[path = "model_cache_duplicate.rs"]
mod cache_duplicate;
#[path = "model_crash_duplicate.rs"]
mod crash_duplicate;
#[path = "model_glass.rs"]
mod glass;
#[path = "model_morph.rs"]
mod morph;
#[path = "model_object_space.rs"]
mod object_space;
/// Re-exported morph word helpers so the rewrite-overlay symbol paths
/// (`model_loading::morph_ctor_fields`, …) resolve literally and not only
/// through the validator's `#[path]` fallback.
pub use morph::{
    morph_ctor_fields, morph_def_ctor_fields, morph_def_release, morph_region_teardown_order,
    morph_set_mesh_tail, morph_teardown_order, MorphCtorFields, MorphDefCtorError, MorphDefFields,
    MorphDefRelease, MORPH_BBOX_MAX_WORD, MORPH_BBOX_MIN_WORD, MORPH_MAGIC,
};
pub use object_space::ObjectSpaceWorld;

use crate::frame_transform::{FrameError, FrameKey, FrameKind, I3dFrameGraph, I3dFrameState};
use crate::joint_state::{I3dJointState, SinglemeshInvalidationState};
use crate::native_transform::{SMatrix, SQuat};
use crate::singlemesh_pose::{MorphPose, SinglemeshPose, SkinPoseError};
use crate::target_state::{I3dTargetState, TargetError};
use lhr_assets::Model;
use std::{fmt, sync::Arc};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ModelKey(pub(crate) FrameKey);
impl ModelKey {
    pub fn root(self) -> FrameKey {
        self.0
    }
}
#[derive(Clone, Debug)]
pub struct LoadedFrame {
    pub key: FrameKey,
    pub references: u32,
    pub owner: Option<crate::scene_ownership::FrameOwner>,
    pub source_index: Option<usize>,
    pub name_bytes: Vec<u8>,
    /// Local original-name (+0x104) projection, distinct from the full current
    /// name (+0x100). Parsed materialization has no model-name prefix operation;
    /// a fresh unnamed model root retains the constructor's null original name.
    pub original_name_bytes: Option<Vec<u8>>,
    pub properties: Vec<u8>,
    pub dummy_bounds: Option<[[f32; 3]; 2]>,
    pub(crate) hr_bounds: crate::mesh_bounds::MeshBoundVolume,
    pub(crate) hr_world_bounds: crate::mesh_bounds::MeshBoundVolume,
    pub(crate) visual_bounds: Option<crate::mesh_bounds::MeshBoundVolume>,
    pub(crate) object_resources: Option<crate::i3d_object::ObjectResourceKey>,
    /// Native BBRD suffix and live orientation, separate from canonical world.
    pub(crate) billboard: Option<billboard::BillboardFrame>,
    pub(crate) morph: Option<morph::MorphFrame>,
    /// A visual LoadImage/derived Duplicate entered resource admission. Native
    /// visual destruction still runs if that call returns before publication.
    pub(crate) visual_admission_attempted: bool,
    /// Standalone `CreateVisual(I3D_VISUAL_OBJECT)` frame created directly
    /// through [`ModelArena::create_visual_object`]; its native `I3D_object`
    /// destructor runs with a null mesh pointer before entering `~I3D_frame`.
    pub(crate) standalone_visual_object: bool,
    /// Per-glow retained material objects. `Some` also records an empty or
    /// interrupted material admission so Close can release its exact prefix.
    pub(crate) lensflare_materials: Option<Vec<crate::visual_resources::MaterialKey>>,
    /// Host retry cursor for the native destructor's forward glow order.
    lensflare_release_cursor: usize,
    pub(crate) projector: Option<crate::frame_projector::I3dProjectorState>,
    pub(crate) mirror: Option<crate::frame_mirror::I3dMirrorState>,
    /// Shadow derived state (PC RVAs 0x50950–0x51a20). Mirror-carrier
    /// precedent: no new `FrameKind` variant; presence is the discriminant.
    pub(crate) shadow: Option<crate::frame_shadow::I3dShadowState>,
    /// Particle-emitter derived state (LS3DF RVAs 0x3cbb0-0x3eb30). Same
    /// carrier precedent as projector/mirror/shadow: no new FrameKind.
    pub(crate) emitor: Option<crate::frame_emitor::I3dEmitorState>,
    /// An emission backend may hold links the arena cannot enumerate.
    pub(crate) emitor_external_emission: bool,
    pub(crate) hr_bounds_error: Option<ModelError>,
    pub(crate) hr_world_bounds_error: Option<ModelError>,
    /// `I3D_visual::vis_bound_w` (+0x184), the cache `UpdateWBoundProc`
    /// (LS3DF 0x5a510) fills; `VISF_WBOUND_VALID` (0x40000) says whether it
    /// is current. A host stop inside the update keeps the stores before it
    /// and records the error, so the flag never vouches for a stale box.
    pub(crate) visual_world_bound_cache: crate::mesh_bounds::MeshBoundVolume,
    pub(crate) visual_world_bound_error: Option<ModelError>,
    /// A `SetSpace(true)` bake that stopped after its first effect. The
    /// stored vertices are partly world space; replaying it would transform
    /// them again, so any further call is refused before any write.
    pub(crate) world_space_bake_interrupted: Option<ModelError>,
    /// Immutable host backing, independent of model membership. This is not a
    /// native mesh/LOD resource allocation or filename reference count.
    pub source: Option<Arc<Model>>,
    /// Common frame+8 userdata pointer projection. A present actor record is
    /// distinct from a null pointer, including when its first word is null.
    pub user_data: crate::actor_frames::FrameUserData,
    alive: bool,
    pub(crate) name_pointer: crate::frame_fast_lookup::OriginalFrameName,
    pub(crate) name_generation: u64,
    pub(crate) name_is_null: bool,
    pub(crate) ff_left: Option<FrameKey>,
    pub(crate) ff_right: Option<FrameKey>,
}
impl LoadedFrame {
    pub(crate) fn is_alive(&self) -> bool {
        self.alive
    }
}
#[derive(Debug)]
pub struct LoadedModel {
    pub key: ModelKey,
    pub frames: Vec<FrameKey>,
    pub(crate) native_capacity: usize,
    pub(crate) growth: usize,
    lifecycle_epoch: u64,
    close_cursor: usize,
    pub(crate) closing: bool,
    filename: Option<ModelFileNameKey>,
    /// Actual fresh I3D_model+150 is null. Owned producer allocations live here;
    /// imported identities without their owner remain explicitly unsupported.
    pub(crate) original_ipol_set: Option<crate::model_animation_runtime::OriginalModelController>,
    /// Owned first LOD skin/morph state for the loaded source hierarchy.
    skin_pose: Option<SinglemeshPose>,
    /// A failed lazy refresh retains its owned prefix and cannot be replayed
    /// as a successful bound merely because the graph set its valid bit.
    skin_pose_error: Option<SkinPoseError>,
    morph_poses: Vec<Option<MorphPose>>,
}
impl LoadedModel {
    pub fn capacity(&self) -> usize {
        self.native_capacity
    }
}
/// Stable identity of the allocation at the native filename pointer minus four.
/// Equal byte strings are distinct allocations; this is not a filename cache.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ModelFileNameKey {
    arena: crate::script_scheduler::FrameReferenceId,
    slot: usize,
}
impl ModelFileNameKey {
    pub(crate) fn projection_slot(self) -> usize {
        self.slot
    }
}
#[derive(Debug)]
pub struct ModelFileName {
    bytes: Vec<u8>,
    references: i32,
}
impl ModelFileName {
    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }
    pub fn references(&self) -> i32 {
        self.references
    }
}
/// Loaded source-index mapping in the shared arena. On failure, the successfully
/// constructed prefix remains inspectable, including any creator references
/// whose transfer was blocked. This host mapping is not a native resource.
#[derive(Debug)]
pub struct SharedModelContent {
    model: ModelKey,
    frames: Vec<FrameKey>,
    transferred_frames: usize,
    arena: crate::script_scheduler::FrameReferenceId,
    epoch: u64,
}
impl SharedModelContent {
    pub fn model(&self) -> ModelKey {
        self.model
    }
    pub fn frames(&self) -> &[FrameKey] {
        &self.frames
    }
    pub fn transferred_frames(&self) -> usize {
        self.transferred_frames
    }
}
#[derive(Debug)]
pub struct SharedModelLoadFailure {
    pub error: ModelError,
    pub partial: SharedModelContent,
}
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ModelError {
    /// The loader's progress callback (LoadHierarchy's `pLoadCallback`)
    /// stopped the host: the load ends at that report, before the entry the
    /// report precedes.
    LoadCallback(String),
    DummyFrameRequired(FrameKey),
    MirrorFrameRequired(FrameKey),
    ShadowFrameRequired(FrameKey),
    /// A live `I3D_shadow` reached the general Release: its destructor
    /// (LS3DF 0x50b90) needs the shadow's visual and texture owners, which
    /// [`ModelArena::release_shadow_frame`] carries. Refused before any
    /// effect.
    ShadowReleaseRequiresBackends(FrameKey),
    /// A shadow's `Close` reached `texture->Release()` with no owner of the
    /// shadow texture here (only the unported render-time texture creation
    /// makes one).
    ShadowTextureOwnerUnavailable(crate::visual_resources::TextureKey),
    EmitorFrameRequired(FrameKey),
    EmitorCleanupUnavailable(FrameKey),
    /// An emitter mesh slot changed with no loaded visual-resource owner to
    /// hold the mesh reference.
    EmitorMeshOwnerUnavailable(FrameKey),
    /// `I3D_emitor::Duplicate` reached a source visual whose mesh has no
    /// owner here (a lensflare, or an object visual without loaded
    /// resources). Refused before any effect.
    EmitorDuplicateSourceUnavailable(FrameKey),
    Frame(FrameError),
    Camera(crate::frame_camera::CameraError),
    Area(crate::frame_area::AreaError),
    Sound(crate::frame_sound::SoundError),
    Occluder(crate::frame_occluder::OccluderError),
    Portal(crate::frame_portal::PortalError),
    Sector(crate::frame_sector::SectorError),
    UnknownModel(ModelKey),
    UnsupportedActiveModelController(ModelKey),
    UnknownFrame(FrameKey),
    Scene(crate::scene_ownership::SceneOwnerError),
    FastFrame(crate::frame_fast_lookup::FastFrameError),
    UnsupportedFrame {
        index: usize,
        kind: u8,
        visual: Option<u8>,
    },
    MissingDummyBounds(usize),
    MissingLightRecord(usize),
    MissingJointRecord(usize),
    MissingSkinRecord(usize),
    MissingTargetRecord(usize),
    Target(TargetError),
    SkinPose(SkinPoseError),
    Morph(crate::singlemorph_state::SinglemorphError),
    Animation(crate::skeletal_animation::SkeletalAnimationError),
    AnimationIdentity,
    AnimationBinding(String),
    AnimationController(crate::animation_controller::ControllerError<std::convert::Infallible>),
    InvalidParent {
        index: usize,
        parent: usize,
    },
    ReferenceOverflow(FrameKey),
    DestructionRequired(FrameKey),
    FrameNotOwned {
        model: ModelKey,
        frame: FrameKey,
    },
    AllocationOverflow,
    IncompleteModel,
    ModelNotEmpty(ModelKey),
    ForeignArena,
    UnavailableOriginalName(FrameKey),
    VisualBoundsUnavailable(FrameKey),
    LoadedVisual(crate::loaded_visual_resources::LoadedVisualError),
    BillboardNumeric(crate::billboard_state::BillboardNumericUnavailable),
    BoundsDepthUnavailable(FrameKey),
    StaleParsedContent(ModelKey),
    Asset(String),
    NativeModelOpenResult(u32),
    LightConstructorUnavailable {
        frame: FrameKey,
        cause: Box<ModelError>,
    },
    OriginalModelOpenUnavailable(&'static str),
    UnknownFilename(ModelFileNameKey),
    FilenameAlreadyOwned(ModelKey),
    FilenameReferenceOverflow(ModelFileNameKey),
    CloseIncomplete(ModelKey),
    OwnershipCycle,
    NestedDestructionUnavailable(FrameKey),
    UnknownActorDataRecord(crate::actor_frames::ActorDataRecordId),
    /// `SetSpace(true)` reached a visual whose override has no owner here
    /// (only the plain and lit objects' `I3D_object::SetSpace` is supported).
    SetSpaceUnsupportedVisual(FrameKey),
    /// A `SetSpace` bake value left the guarded PC24 arithmetic domain.
    SetSpaceNumeric(FrameKey),
    /// A previous `SetSpace(true)` on this visual stopped after its first
    /// effect; replaying it would re-transform the stored vertices.
    SetSpaceInterrupted(FrameKey),
    /// `LockVertices` returned null for a level with vertices to transform,
    /// which native would dereference.
    VertexLockUnavailable {
        frame: FrameKey,
        index: u32,
    },
    /// `GetLOD(index)` returned null where native calls through it.
    MeshLodUnavailable {
        frame: FrameKey,
        index: u32,
    },
}
impl From<FrameError> for ModelError {
    fn from(e: FrameError) -> Self {
        Self::Frame(e)
    }
}
impl fmt::Display for ModelError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "model materialization: {self:?}")
    }
}
impl std::error::Error for ModelError {}

/// Admitted original LoadHierarchy callback configuration. The cache thunk
/// remains present even when the user callback is null; event16 would require
/// that callback and is not admitted by this static-resource path.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum StaticModelLoadProfile {
    NoCallback,
    CacheThunkNoOuter,
}
impl StaticModelLoadProfile {
    pub fn flags(self) -> u32 {
        match self {
            Self::NoCallback => 0,
            Self::CacheThunkNoOuter => 0x10,
        }
    }
    pub fn has_callback_thunk(self) -> bool {
        self == Self::CacheThunkNoOuter
    }
}
/// Stable keys are never reused. The graph owns transform caches; this arena
/// owns reference counts, model/scene membership, names and fast-tree links.
#[derive(Debug, Default)]
pub struct ModelArena {
    pub(crate) frame_name_locale: crate::frame_name_comparison::Ls3dfNameLocale,
    pub(crate) presentation_lighting:
        std::cell::RefCell<crate::presentation_lighting::PresentationLighting>,
    pub(crate) graph: I3dFrameGraph,
    pub(crate) frames: Vec<LoadedFrame>,
    pub(crate) models: Vec<LoadedModel>,
    pub(crate) scenes: Vec<crate::scene_ownership::SceneFrameOwner>,
    pub(crate) sectors: Vec<crate::scene_ownership::SectorFrame>,
    pub(crate) portal_frames: Vec<crate::frame_portal::PortalFrame>,
    pub(crate) portal_version: u32,
    pub(crate) portal_allocation_calls: usize,
    pub(crate) portal_fail_on_call: Option<usize>,
    pub(crate) sector_storage: crate::frame_sector::SectorStorage,
    pub(crate) cameras: Vec<crate::frame_camera::CameraFrame>,
    pub(crate) areas: Vec<crate::frame_area::AreaFrame>,
    pub(crate) area_storage: crate::frame_area::AreaStorage,
    pub(crate) sound_frames: Vec<crate::frame_sound::SoundFrame>,
    pub(crate) sound_backend: Option<crate::frame_sound::HostSoundBackend>,
    pub(crate) occluders: Vec<crate::frame_occluder::OccluderFrame>,
    pub(crate) occluder_storage: crate::frame_occluder::OccluderStorage,
    /// Particle-renderer singleton (InitParticle/CloseParticle RVAs
    /// 0x3cbb0/0x3cc70). Arena-owned analog of pParticleVisual.
    pub(crate) particle_visual: Option<crate::frame_emitor::I3dParticleVisualState>,
    /// Host analog of `globalShadowList` (PC RVA 0x50950 ctor push_back /
    /// 0x50b90 swap-remove; traversed by 0x51480). Insertion order mirrors the
    /// native `C_list`; capacity growth is fallible (`try_reserve`).
    pub(crate) shadow_registry: Vec<FrameKey>,
    pub(crate) sector_version: u32,
    /// m_UpdateSoundProperties throttle statics (PC RVA 0x4aaa0): the native
    /// function-static armed flag (DAT_101b4e74 bit0) and last_time
    /// (DAT_101b4e70) via timeGetTime. Per-arena so two scenes cannot share
    /// throttle state (documented deviation from the process-shared native).
    pub(crate) eax_armed: bool,
    pub(crate) eax_last_ms: u32,
    destruction_depth: usize,
    pub(crate) light_random: crate::frame_light::LightCrtRandom,
    material_driver_time: i32,
    pub(crate) last_destroyed_frame: Option<FrameKey>,
    next_name_generation: u64,
    lookup_owner: crate::frame_lookup::FrameLookupOwner,
    pub(crate) fast_tree: crate::arena_frame_names::ArenaFastTree,
    pub(crate) callbacks: crate::frame_callback::FrameCallbacks,
    actor_data_records: Vec<crate::actor_frames::ActorDataRecord>,
    filenames: Vec<Option<ModelFileName>>,
    static_load_profile: Option<StaticModelLoadProfile>,
    pub(crate) loaded_visual_resources:
        Option<crate::loaded_visual_resources::LoadedVisualResources>,
    /// Non-owning vehicle texture slots. Their indices survive adapter
    /// recreation and are never reassigned during this arena's lifetime.
    pub(crate) vehicle_texture_keys: Vec<crate::visual_resources::TextureKey>,
    /// The driver's `I3D_animation_set` heap (`CreateAnimationSet`, LS3DF
    /// 0x192c0), whose sets the anim cache holds.
    pub(crate) animation_sets: crate::animation_set_store::AnimationSetArena,
    /// Driver-created `I3D_pose` objects (`CreatePose`, LS3DF 0x19320) and
    /// their refcounts, shared by the models' interpolators.
    pub(crate) poses: crate::animation_pose::PoseRegistry,
}
/// Borrowed target for explicit host skeletal playback in the actual shared
/// scene arena. It owns no frames, controller, source mapping or pose copy.
/// Original game animation selection and the model's native controller producer
/// remain separate, unsupported operations.
pub struct SharedAnimationModel<'a> {
    arena: &'a mut ModelArena,
    model: ModelKey,
}
impl<'a> SharedAnimationModel<'a> {
    pub fn borrow(arena: &'a mut ModelArena, model: ModelKey) -> Result<Self, ModelError> {
        let view = Self { arena, model };
        view.source_mapping()?;
        Ok(view)
    }
    /// Re-read current membership, source identity and source indices.
    /// Incomplete mappings, mixed sources and external surviving frames cannot
    /// stand in for the model's current source hierarchy.
    pub(crate) fn source_mapping(&self) -> Result<(Arc<Model>, Vec<FrameKey>), ModelError> {
        let loaded = self.arena.model(self.model)?;
        if loaded.closing {
            return Err(ModelError::CloseIncomplete(self.model));
        }
        if loaded.original_ipol_set.is_some() {
            return Err(ModelError::UnsupportedActiveModelController(self.model));
        }
        let source = loaded
            .frames
            .first()
            .and_then(|key| self.arena.frame(*key).ok())
            .and_then(|frame| frame.source.as_ref())
            .cloned()
            .ok_or(ModelError::IncompleteModel)?;
        let mut keys = vec![None; source.frames.len()];
        for &key in &loaded.frames {
            let frame = self.arena.frame(key)?;
            let index = frame.source_index.ok_or(ModelError::AnimationIdentity)?;
            if frame.owner != Some(crate::scene_ownership::FrameOwner::Model(self.model))
                || !frame
                    .source
                    .as_ref()
                    .is_some_and(|s| Arc::ptr_eq(s, &source))
                || index >= keys.len()
                || keys[index].replace(key).is_some()
            {
                return Err(ModelError::AnimationIdentity);
            }
        }
        let keys = keys
            .into_iter()
            .collect::<Option<Vec<_>>>()
            .ok_or(ModelError::IncompleteModel)?;
        Ok((source, keys))
    }
    pub(crate) fn arena(&self) -> &ModelArena {
        self.arena
    }
    pub(crate) fn root(&self) -> FrameKey {
        self.model.root()
    }
    pub(crate) fn lifecycle_epoch(&self) -> Result<u64, ModelError> {
        self.arena.lifecycle_epoch(self.model)
    }
    pub(crate) fn mark_animated(&mut self, frame: FrameKey) -> Result<(), ModelError> {
        self.arena.graph.mark_animated(frame)?;
        Ok(())
    }
    pub(crate) fn apply_animation_sample(
        &mut self,
        sample: crate::skeletal_animation::SampledFrame,
    ) -> Result<(), ModelError> {
        if let Some(position) = sample.position {
            self.arena.graph.assign_position(sample.frame, position)?;
        }
        if let Some(rotation) = sample.rotation {
            self.arena
                .graph
                .apply_evaluated_rotation(sample.frame, rotation)?;
        }
        Ok(())
    }
    pub(crate) fn update_animation_model(&mut self) -> Result<(), ModelError> {
        self.arena.update_frame(self.model.root())
    }
    pub(crate) fn prepare_skin_pose(&mut self) -> Result<(), ModelError> {
        // Shared rendering owns its real pose and refreshes lazily after Joint
        // invalidation. Never build the detached MaterializedModel pose here.
        let (_, keys) = self.source_mapping()?;
        for key in keys {
            if self.arena.state(key)?.kind == FrameKind::Singlemesh {
                self.arena.refresh_owned_singlemesh_pose(key)?;
            }
        }
        Ok(())
    }
}
// Non-reused allocation identities for actual ArenaActorDataRecord owners.
// No actor values, host pointers or additional record registry are stored here.
static NEXT_ACTOR_RECORD_VEHICLE_OFFSET: std::sync::atomic::AtomicU32 =
    std::sync::atomic::AtomicU32::new(0);
/// Live child-hierarchy copy queue from one `duplicate_live_children`
/// run. Entries are `(live target owner, duplicate)` in native
/// `DuplTargetList` (source depth-first) order for post-`SetName`
/// relinking. The native shadow queue has no projection: `FrameKind`
/// admits no `FRAME_SHADOW`, so the re-aim loop is empty by
/// construction.
#[derive(Debug, Default)]
pub struct LiveDuplicateQueues {
    pub targets: Vec<(FrameKey, FrameKey)>,
}

impl ModelArena {
    /// Enable or disable permissive intake of original 2002 PC Mafia data
    /// quirks (non-finite floats, degenerate transforms/skins, plain morph
    /// visuals in world scenes, and non-fatal visual subtype / lightmap
    /// fallbacks). Defaults to `false` so strict unit tests remain unchanged.
    pub fn set_permissive_original_data(&mut self, enabled: bool) {
        self.graph.set_permissive_original_data(enabled);
    }

    pub fn permissive_original_data(&self) -> bool {
        self.graph.permissive_original_data()
    }

    /// The driver's animation sets (`I3D_driver::CreateAnimationSet`).
    pub fn animation_sets(&self) -> &crate::animation_set_store::AnimationSetArena {
        &self.animation_sets
    }
    pub fn animation_sets_mut(&mut self) -> &mut crate::animation_set_store::AnimationSetArena {
        &mut self.animation_sets
    }
    pub(crate) fn mark_loaded_model_root(&mut self, key: FrameKey) -> Result<(), ModelError> {
        self.graph.mark_loaded_root_fields(key)?;
        self.update_frame(key)
    }
    /// Actual live arena slots, excluding retained host tombstone metadata.
    pub fn live_frame_count(&self) -> usize {
        self.frames.iter().filter(|frame| frame.alive).count()
    }
    /// A real sound node in the shared hierarchy, with the base constructor's
    /// reference and transform ownership. The audio owner supplies its tail.
    pub fn create_sound_frame(&mut self) -> Result<FrameKey, ModelError> {
        self.insert(I3dFrameState::sound(), None, Vec::new(), Vec::new(), None)
    }
    /// Original `I3D_target::I3D_target` (`FRAME_TARGET = 7`, LS3DF RVA
    /// `0x59490`): inserts a `FrameKind::Target` frame with its creator
    /// reference and registers `I3dTargetState::default()` (`flags = 1`, empty
    /// frame list) on the frame graph.
    pub fn create_target_frame(&mut self) -> Result<FrameKey, ModelError> {
        let key = self.insert(I3dFrameState::target(), None, Vec::new(), Vec::new(), None)?;
        if let Err(error) = self.graph.register_target(key, I3dTargetState::default()) {
            let _ = self.graph.destroy_base(key);
            if let Ok(index) = self.frame_index(key) {
                self.frames[index].alive = false;
                self.frames[index].references = 0;
            }
            return Err(error.into());
        }
        Ok(key)
    }
    /// Read-only view of a live target frame's registered [`I3dTargetState`].
    pub fn target_state(&self, target: FrameKey) -> Result<&I3dTargetState, ModelError> {
        self.frame(target)?;
        Ok(self.graph.target_state(target)?)
    }
    /// Original `I3D_target::AddToTarget` (LS3DF RVA `0x596f0`): validates
    /// `target` and `frame` as live arena frames and delegates to
    /// `TargetRegistry::add_to_target` (self-link is a no-op; removes `frame`
    /// from any prior target if `0x4000` is set; appends `frame` to `target`'s
    /// [`I3dTargetState`] and sets `0x4000`).
    pub fn target_add_frame(
        &mut self,
        target: FrameKey,
        frame: FrameKey,
    ) -> Result<(), ModelError> {
        self.frame(target)?;
        self.frame(frame)?;
        self.graph.add_duplicate_target_member(target, frame)?;
        Ok(())
    }
    /// Original `I3D_target::DeleteFromTarget` (LS3DF RVA `0x597f0`): validates
    /// `target` and `frame`, delegates swap-remove to
    /// `TargetRegistry::remove_from_target` on `target`'s [`I3dTargetState`],
    /// and clears `frame`'s `0x4000` target-member bit when removed. Returns
    /// `Ok(())` when `frame` is not a member of `target` (mirroring native
    /// non-fatal `I3DERR_OBJECTNOTFOUND`).
    pub fn target_delete_frame(
        &mut self,
        target: FrameKey,
        frame: FrameKey,
    ) -> Result<(), ModelError> {
        self.frame(target)?;
        self.frame(frame)?;
        let state = self.graph.target_state(target)?.clone();
        if !state.frames().contains(&frame) {
            return Ok(());
        }
        for &linked in state.frames() {
            self.graph.state(linked)?;
        }
        let mut temp_registry = crate::target_state::TargetRegistry::default();
        temp_registry
            .insert(target, state)
            .map_err(ModelError::Target)?;
        let mut frame_flags = self.graph.state(frame)?.flags;
        let removed = temp_registry
            .remove_from_target(target, frame, &mut frame_flags)
            .map_err(ModelError::Target)?;
        if !removed {
            return Ok(());
        }
        let updated_state = temp_registry
            .state(target)
            .map_err(ModelError::Target)?
            .clone();
        self.graph.destroy_derived(target)?;
        self.graph.register_target(target, updated_state)?;
        self.graph.change_flags(frame, 0x4000, 0)?;
        Ok(())
    }
    /// FUNCTION: GAME `0x4087b0` (`UnlinkAllFrameChild`, `C_actor.cpp:1859`).
    /// Collects all direct children of `frame` in forward sibling (`m_pNext`)
    /// order first, then unlinks each via `link_frame(child, None, 0)`.
    pub fn unlink_all_frame_children(&mut self, frame: FrameKey) -> Result<(), ModelError> {
        self.frame(frame)?;
        let mut children = Vec::new();
        let mut current = self.links(frame)?.child;
        while let Some(child) = current {
            children.push(child);
            current = self.links(child)?.next;
        }
        for child in children {
            self.link_frame(child, None, 0)?;
        }
        Ok(())
    }
    /// Driver `CreatePose` (LS3DF RVA `0x19320`): allocates a fresh arena-owned
    /// `I3D_pose` with `refcount = 1` and unit scale `(1, 1, 1)`.
    pub fn create_pose(
        &mut self,
    ) -> Result<crate::animation_controller::PoseId, crate::animation_pose::PoseRegistryError> {
        self.poses.create_pose()
    }
    /// Read-only view of a live arena-owned `I3D_pose`.
    pub fn pose(
        &self,
        pose: crate::animation_controller::PoseId,
    ) -> Option<&crate::animation_pose::I3dPose> {
        self.poses.pose(pose)
    }
    /// Releases one reference on an arena-owned `I3D_pose` (`I3D_pose::Release`,
    /// LS3DF RVA `0x45980`), destroying it when the refcount reaches zero.
    pub fn release_pose(
        &mut self,
        pose: crate::animation_controller::PoseId,
    ) -> Result<i32, crate::animation_pose::PoseRegistryError> {
        self.poses.release(pose)
    }
    /// Ergonomic wrapper for `I3D_model::SetPose(name, pose)` (LS3DF RVA
    /// `0x34210`) using the host controller allocation policy. Returns the
    /// native result word (`0` on hit, `0x8000_0006` on miss).
    pub fn set_model_pose_named(
        &mut self,
        model: ModelKey,
        frame_name: &[u8],
        pose: crate::animation_controller::PoseId,
    ) -> Result<u32, ModelError> {
        self.set_model_pose_named_host(model, frame_name, pose)
    }
    /// Ergonomic wrapper for `I3D_model::SetPoseBlend(blend)` (LS3DF RVA
    /// `0x342b0`): stores `blend`'s exact IEEE-754 bits on every interpolator
    /// without clamping. Returns `0` on success or `0x8000_0006` when the
    /// model has no animation controller.
    pub fn set_model_pose_blend(&mut self, model: ModelKey, blend: f32) -> Result<u32, ModelError> {
        struct ArenaHostControllerFactory;
        impl crate::model_animation_runtime::ModelControllerFactory for ArenaHostControllerFactory {
            type Error = std::convert::Infallible;
            fn allocate(
                &mut self,
                owner: crate::model_animation_runtime::ModelAnimationDestination,
            ) -> Result<
                Option<crate::model_animation_runtime::ModelControllerAllocation>,
                Self::Error,
            > {
                Ok(Some(
                    crate::model_animation_runtime::ModelControllerAllocation::new(owner, false),
                ))
            }
            fn allocation_failed(
                &mut self,
                _: crate::model_animation_runtime::ModelControllerAllocationFailure,
            ) -> Result<(), Self::Error> {
                unreachable!("host Box allocation does not return a native null")
            }
        }
        self.set_original_model_pose_blend(model, blend.to_bits(), &mut ArenaHostControllerFactory)
            .map_err(|error| ModelError::AnimationBinding(format!("SetPoseBlend: {error:?}")))
    }
    /// Ergonomic wrapper for `I3D_model::Tick(delta)` over the model's owned
    /// animation controller (`tick_original_model_animation`).
    pub fn tick_model(
        &mut self,
        model: ModelKey,
        delta: i32,
    ) -> Result<bool, crate::model_animation_runtime::ModelAnimationTickError> {
        self.tick_original_model_animation(model, delta)
    }
    /// Host frame publication boundary: unlock the actual retained manager
    /// buffers before CPU inspection/draw or explicit resource destruction.
    /// This is not a reconstruction of the original driver's whole frame loop.
    pub fn publish_runtime_buffers(&mut self) -> Result<(), ModelError> {
        if let Some(owner) = self.loaded_visual_resources.as_mut() {
            owner
                .game_unlock_frame_buffers()
                .map_err(ModelError::LoadedVisual)?;
        }
        Ok(())
    }
    pub(crate) fn lookup_reference(
        &self,
        key: FrameKey,
    ) -> crate::script_scheduler::FrameReferenceId {
        self.lookup_owner.reference(key.0)
    }
    // Reserve identities for the whole name, including the NUL and a gap
    // before the next aligned allocation. Interior pointers stay unique after
    // a rename without allocating a table or retaining the old string.
    pub(crate) fn fresh_name_generation(&mut self, length: usize) -> Result<u64, ModelError> {
        let generation = self.next_name_generation;
        self.next_name_generation = generation
            .checked_add(length as u64)
            .and_then(|end| end.checked_add(2))
            .and_then(|end| end.checked_next_multiple_of(4))
            .ok_or(ModelError::AllocationOverflow)?;
        Ok(generation)
    }
    pub(crate) fn insert(
        &mut self,
        state: I3dFrameState,
        source_index: Option<usize>,
        name_bytes: Vec<u8>,
        properties: Vec<u8>,
        dummy_bounds: Option<[[f32; 3]; 2]>,
    ) -> Result<FrameKey, ModelError> {
        self.frames
            .try_reserve(1)
            .map_err(|_| ModelError::AllocationOverflow)?;
        let name_generation = self.fresh_name_generation(name_bytes.len())?;
        let key = if state.kind == FrameKind::Singlemesh {
            // PC constructor RVA0x54240 initializes this counter to -300.
            // This is only its binding/invalidation field projection; mesh
            // data remains owned by the parsed source, not a native pointer.
            self.graph.insert_singlemesh_binding(
                state,
                SinglemeshInvalidationState {
                    joints_changed: (-300_i32) as u32,
                },
                true,
            )?
        } else {
            self.graph.insert(state)?
        };
        // Native LoadImage skips the name allocation/stores for byte length0.
        let original_name_bytes =
            (source_index.is_some() && !name_bytes.is_empty()).then(|| name_bytes.clone());
        let name_is_null = original_name_bytes.is_none();
        self.frames.push(LoadedFrame {
            key,
            references: 1,
            owner: None,
            source_index,
            name_bytes,
            original_name_bytes,
            properties,
            dummy_bounds,
            hr_bounds: crate::mesh_bounds::MeshBoundVolume::CONSTRUCTOR,
            hr_world_bounds: crate::mesh_bounds::MeshBoundVolume::CONSTRUCTOR,
            visual_bounds: None,
            object_resources: None,
            billboard: None,
            morph: None,
            visual_admission_attempted: false,
            standalone_visual_object: false,
            lensflare_materials: None,
            lensflare_release_cursor: 0,
            projector: None,
            mirror: None,
            shadow: None,
            emitor: None,
            emitor_external_emission: false,
            hr_bounds_error: None,
            hr_world_bounds_error: None,
            visual_world_bound_cache: crate::mesh_bounds::MeshBoundVolume::CONSTRUCTOR,
            visual_world_bound_error: None,
            world_space_bake_interrupted: None,
            source: None,
            user_data: crate::actor_frames::FrameUserData::Null,
            alive: true,
            name_is_null,
            name_generation,
            name_pointer: if name_is_null {
                crate::frame_fast_lookup::OriginalFrameName::Null
            } else {
                crate::frame_fast_lookup::OriginalFrameName::Offset(0)
            },
            ff_left: None,
            ff_right: None,
        });
        Ok(key)
    }
    fn load_parsed_frame(
        &mut self,
        source_model: &Arc<Model>,
        source_frame_keys: &mut Vec<FrameKey>,
        morph_poses: &mut Vec<Option<MorphPose>>,
        index: usize,
        billboard_source: Option<lhr_assets::BillboardSource>,
    ) -> Result<(), ModelError> {
        let source = &source_model.frames[index];
        let mut state = match (source.kind, source.visual) {
            (1, Some(0 | 1 | 4 | 5)) => I3dFrameState::mesh(),
            (1, Some(6)) => I3dFrameState::lensflare(),
            (1, Some(8)) => I3dFrameState::model(),
            (1, Some(2 | 3)) => {
                let mut state = I3dFrameState::mesh();
                state.kind = FrameKind::Singlemesh;
                state
            }
            (2, None) => {
                let mut state = I3dFrameState::model();
                state.kind = FrameKind::Light;
                state
            }
            (5, None) => {
                let mut state = I3dFrameState::model();
                state.kind = FrameKind::Sector;
                state.flags |= 0x08080000;
                state
            }
            (6, None) => I3dFrameState::dummy(),
            (7, None) => I3dFrameState::target(),
            (10, None) => I3dFrameState::joint(),
            (12, None) => {
                let mut state = I3dFrameState::model();
                state.kind = FrameKind::Occluder;
                state.flags |= 0x08100000;
                state
            }
            _ => {
                return Err(ModelError::UnsupportedFrame {
                    index,
                    kind: source.kind,
                    visual: source.visual,
                });
            }
        };
        if (source.visual == Some(4)) != billboard_source.is_some()
            || billboard_source.is_some_and(|suffix| suffix.frame_index != index)
        {
            return Err(ModelError::UnsupportedFrame {
                index,
                kind: source.kind,
                visual: source.visual,
            });
        }
        if source.visual == Some(6) && source.lensflare.is_none() {
            return Err(ModelError::UnsupportedFrame {
                index,
                kind: source.kind,
                visual: source.visual,
            });
        }
        if source.visual != Some(6) && source.lensflare.is_some() {
            return Err(ModelError::UnsupportedFrame {
                index,
                kind: source.kind,
                visual: source.visual,
            });
        }
        if source.visual == Some(8) && source.mirror.is_none() {
            return Err(ModelError::UnsupportedFrame {
                index,
                kind: source.kind,
                visual: source.visual,
            });
        }
        if source.visual != Some(8) && source.mirror.is_some() {
            return Err(ModelError::UnsupportedFrame {
                index,
                kind: source.kind,
                visual: source.visual,
            });
        }
        if source.kind == 2 && source.light.is_none() {
            return Err(ModelError::MissingLightRecord(index));
        }
        if source.kind == 5 && source.sector.is_none() {
            return Err(crate::frame_sector::SectorError::MissingRecord.into());
        }
        if source.kind == 12 && source.occluder.is_none() {
            return Err(crate::frame_occluder::OccluderError::GeometryUnavailable.into());
        }
        if source.kind == 6 && source.dummy_bounds.is_none() {
            return Err(ModelError::MissingDummyBounds(index));
        }
        if source.kind == 7 && source.target.is_none() {
            return Err(ModelError::MissingTargetRecord(index));
        }
        if source.kind != 7 && source.target.is_some() {
            return Err(ModelError::UnsupportedFrame {
                index,
                kind: source.kind,
                visual: source.visual,
            });
        }
        if source.kind == 10 && source.joint.is_none() {
            return Err(ModelError::MissingJointRecord(index));
        }
        if matches!(source.visual, Some(2 | 3))
            && (source.skin.is_none() || source.lods.is_empty() || source.instance.is_some())
        {
            return Err(ModelError::MissingSkinRecord(index));
        }
        if source.kind == 1 {
            state.visual_flags = u32::from(u16::from_le_bytes([
                source.render_flags,
                source.logic_flags,
            ]));
            if source.visual == Some(8) {
                state.visual_flags = (state.visual_flags & !crate::frame_mirror::VISF_WBOUND_VALID)
                    | crate::frame_mirror::VISF_BOUND_VALID;
            }
        }
        let parent = match source.parent {
            Some(parent) => Some(
                *source_frame_keys
                    .get(parent)
                    .filter(|_| parent < index)
                    .ok_or(ModelError::InvalidParent { index, parent })?,
            ),
            None => None,
        };
        let morph = if source.visual == Some(3) {
            Some(MorphPose::from_frame(source).map_err(ModelError::SkinPose)?)
        } else {
            if source.morph.is_some() && source.visual != Some(5) {
                return Err(ModelError::SkinPose(SkinPoseError::Source(
                    "morph on non-singlemorph frame",
                )));
            }
            None
        };
        let plain_morph = if source.visual == Some(5) {
            if source.skin.is_some() {
                return Err(ModelError::Morph(
                    crate::singlemorph_state::SinglemorphError::Definition,
                ));
            }
            Some(morph::MorphFrame::load(source.morph.as_ref().ok_or(
                ModelError::Morph(crate::singlemorph_state::SinglemorphError::Definition),
            )?)?)
        } else {
            None
        };
        let mirror_state = if let Some(mirror) = &source.mirror {
            let mut verts = Vec::new();
            verts
                .try_reserve(mirror.vertices.len())
                .map_err(|_| ModelError::AllocationOverflow)?;
            verts.extend_from_slice(&mirror.vertices);
            let mut faces = Vec::new();
            faces
                .try_reserve(mirror.faces.len())
                .map_err(|_| ModelError::AllocationOverflow)?;
            faces.extend_from_slice(&mirror.faces);
            let mut state = crate::frame_mirror::I3dMirrorState::constructor();
            state.view_box = SMatrix {
                elements: mirror.view_box,
            };
            state.color = mirror.color;
            state.range = mirror.range;
            state.mirror_flags = (state.mirror_flags & !crate::frame_mirror::MIRF_PREPARED)
                | crate::frame_mirror::MIRF_VIEW_BOX;
            state.verts = verts;
            state.faces = faces;
            Some((
                state,
                crate::mesh_bounds::MeshBoundVolume {
                    bbox: [mirror.bbox_min, mirror.bbox_max],
                    center: mirror.bsphere_pos,
                    radius: mirror.bsphere_radius,
                },
            ))
        } else {
            None
        };
        source_frame_keys
            .try_reserve(1)
            .map_err(|_| ModelError::AllocationOverflow)?;
        morph_poses
            .try_reserve(1)
            .map_err(|_| ModelError::AllocationOverflow)?;
        if source.kind == 12 {
            self.occluders
                .try_reserve(1)
                .map_err(|_| ModelError::AllocationOverflow)?;
        }
        if source.kind == 5 {
            self.sectors
                .try_reserve(1)
                .map_err(|_| ModelError::AllocationOverflow)?;
        }
        let key = self.insert(
            state,
            Some(index),
            source.name_bytes.clone(),
            source.properties.clone(),
            source.dummy_bounds,
        )?;
        if source.kind == 12 {
            self.finish_occluder_constructor(key);
        }
        if source.kind == 5 {
            self.finish_sector_constructor(crate::scene_ownership::SectorKey(key));
        }
        let fi = self.frame_index(key)?;
        self.frames[fi].source = Some(Arc::clone(source_model));
        self.frames[fi].morph = plain_morph;
        self.frames[fi].billboard = billboard_source.map(billboard::BillboardFrame::from_source);
        if let Some(lensflare) = &source.lensflare {
            if !lensflare.glows.is_empty() {
                // I3D_lensflare::LoadImage sets this fixed local volume after
                // successfully retaining the source glow/material associations.
                self.frames[fi].visual_bounds = Some(crate::mesh_bounds::MeshBoundVolume {
                    bbox: [[-0.05; 3], [0.05; 3]],
                    center: [0.; 3],
                    radius: 0.01,
                });
            }
        }
        if let Some((mirror_state, bounds)) = mirror_state {
            self.frames[fi].mirror = Some(mirror_state);
            self.frames[fi].visual_bounds = Some(bounds);
        }
        morph_poses.push(morph);
        source_frame_keys.push(key);
        // LS3DF `I3D_frame::LoadImage` (`0x1001d1c0`, `0x1001d24a..0x1001d255`):
        // when the loaded frame name is non-empty and `renderState[RS_FAST_FIND]`
        // is enabled, register the frame in the fast-find tree (`AddToFFTree`).
        if !source.name_bytes.is_empty() && self.fast_tree.enabled {
            self.register_frame_name(key)?;
        }
        if source.kind == 2 {
            self.finish_light_constructor(key)?;
        }
        if source.kind == 7 {
            self.graph.register_target(key, I3dTargetState::default())?;
        }
        // LoadImage links earlier parents before storing the common local SRT.
        if parent.is_some() {
            self.link_frame(key, parent, 0)?;
        }
        let intake = self.graph.apply_common_load_image_fields(
            key,
            source.position,
            source.scale,
            SQuat {
                wxyz: source.rotation_wxyz,
            },
            source.culling,
        );
        if source.kind == 2 {
            // PC RVA 0x21530 order: frame intake before the 0x28 dtaRead;
            // intake failure carries the Light LoadImage fault marker.
            let light = source
                .light
                .as_ref()
                .ok_or(ModelError::MissingLightRecord(index))?;
            self.graph
                .apply_light_load_image_checked(key, light, intake)
                .map_err(ModelError::from)?;
        } else {
            intake.map_err(ModelError::from)?;
        }
        if source.kind == 10 {
            let joint = source
                .joint
                .as_ref()
                .ok_or(ModelError::MissingJointRecord(index))?;
            self.graph.apply_joint_load_image_fields(
                key,
                SMatrix {
                    elements: joint.bone_matrix,
                },
                joint.index,
            )?;
        }
        if source.kind == 5 {
            let sector = source.sector.as_ref().ok_or(ModelError::Sector(
                crate::frame_sector::SectorError::MissingRecord,
            ))?;
            if let Some(error) =
                self.load_sector_record(crate::scene_ownership::SectorKey(key), sector)?
            {
                return Err(ModelError::NativeModelOpenResult(error));
            }
        }
        if source.kind == 12 {
            let record = source.occluder.as_ref().ok_or(ModelError::Occluder(
                crate::frame_occluder::OccluderError::GeometryUnavailable,
            ))?;
            let key = self.occluder_key(key)?;
            let mut image_error = 0;
            self.occluder_load_geometry(key, &record.vertices, &record.faces, &mut image_error)?;
            if image_error != 0 {
                return Err(crate::frame_occluder::OccluderError::ImageError(image_error).into());
            }
        }
        Ok(())
    }
    /// Original I3D_model::I3D_model, PC RVA 0x33410 (VA 0x10033410; REA
    /// formed Ghidra body FUN_10033410 in LS3DF.dll
    /// e211c85009440d6c032f2074d79184f074a9a046574648745c2594b4cef178a6,
    /// ev_2f374fe72c2b5cca29b5acebad74fd30adffa48b28cbf21f0c486f745f23937d;
    /// mafia-re ls3df/I3D/frames/I3d_model.cpp:14-21 at pin 113b5b6).
    /// Confirm-only on this pre-existing constructor: the three
    /// derived words are file_name NULL, ipol_set NULL and m_Type
    /// FRAME_MODEL on top of the base-frame projection (the live kind,
    /// identity local/world matrices, unit scale, identity rotation, ctor
    /// flags and empty name stores are covered by `I3dFrameState::model`).
    /// Host growth accounting (native_capacity/growth, lifecycle epoch,
    /// close cursor) stays a host allocation discipline, disclosed.
    pub fn create_model(&mut self) -> Result<ModelKey, ModelError> {
        self.models
            .try_reserve(1)
            .map_err(|_| ModelError::AllocationOverflow)?;
        let key =
            ModelKey(self.insert(I3dFrameState::model(), None, Vec::new(), Vec::new(), None)?);
        self.models.push(LoadedModel {
            key,
            frames: Vec::new(),
            native_capacity: 0,
            growth: 32,
            lifecycle_epoch: 0,
            close_cursor: 0,
            closing: false,
            filename: None,
            original_ipol_set: None,
            skin_pose: None,
            skin_pose_error: None,
            morph_poses: Vec::new(),
        });
        Ok(key)
    }
    /// Descriptive projection of the owned-list naming helper at PC RVA0x33ac0.
    /// The model's current full name prefixes each owned frame's original local
    /// name. Hierarchy child order and model membership are distinct here.
    pub fn propagate_model_name(&mut self, model: ModelKey) -> Result<(), ModelError> {
        let mi = self.model_index(model)?;
        if self.models[mi].closing {
            return Err(ModelError::CloseIncomplete(model));
        }
        let prefix = self.frame(model.root())?.name_bytes.clone();
        let prefix = &prefix[..prefix.iter().position(|&b| b == 0).unwrap_or(prefix.len())];
        for index in 0..self.models[mi].frames.len() {
            let key = self.models[mi].frames[index];
            if prefix.is_empty() {
                self.reset_frame_model_name(key)?;
            } else {
                self.set_frame_model_name(key, prefix)?;
            }
        }
        Ok(())
    }
    /// SetModelName1b800: allocate prefix+'.'+original before removing the old
    /// fast-tree registration/allocation, then register the new full name.
    pub fn set_frame_model_name(&mut self, key: FrameKey, prefix: &[u8]) -> Result<(), ModelError> {
        use crate::frame_fast_lookup::OriginalFrameName;
        let fi = self.frame_index(key)?;
        if matches!(
            self.frames[fi].name_pointer,
            OriginalFrameName::Released { .. }
        ) {
            return Err(ModelError::UnavailableOriginalName(key));
        }
        let prefix = &prefix[..prefix.iter().position(|&b| b == 0).unwrap_or(prefix.len())];
        let original = self.frames[fi]
            .original_name_bytes
            .as_deref()
            .unwrap_or(b"");
        let original = &original[..original
            .iter()
            .position(|&b| b == 0)
            .unwrap_or(original.len())];
        let size = prefix
            .len()
            .checked_add(original.len())
            .and_then(|n| n.checked_add(2))
            .ok_or(ModelError::AllocationOverflow)?;
        let mut full = Vec::new();
        full.try_reserve_exact(size)
            .map_err(|_| ModelError::AllocationOverflow)?;
        full.extend_from_slice(prefix);
        full.push(b'.');
        full.extend_from_slice(original);
        let local = original.to_vec();
        let generation = self.fresh_name_generation(full.len())?;
        self.remove_frame_name_registration(key)?;
        let frame = &mut self.frames[fi];
        frame.name_bytes = full;
        frame.name_generation = generation;
        frame.original_name_bytes = Some(local);
        frame.name_is_null = false;
        frame.name_pointer = OriginalFrameName::Offset(prefix.len() + 1);
        if self.fast_tree.enabled {
            self.register_frame_name(key)?;
        }
        Ok(())
    }
    /// ResetModelName1b8f0 keeps the original local name and returns its pointer
    /// to the allocation start. Registration removal precedes allocation.
    pub fn reset_frame_model_name(&mut self, key: FrameKey) -> Result<(), ModelError> {
        use crate::frame_fast_lookup::OriginalFrameName;
        let fi = self.frame_index(key)?;
        let frame = &self.frames[fi];
        if matches!(frame.name_pointer, OriginalFrameName::Released { .. }) {
            return Err(ModelError::UnavailableOriginalName(key));
        }
        if frame.name_pointer == OriginalFrameName::Offset(0)
            || (frame.name_is_null && frame.name_pointer == OriginalFrameName::Null)
        {
            return Ok(());
        }
        self.remove_frame_name_registration(key)?;
        let local = self.frames[fi].original_name_bytes.as_deref();
        let Some(local) = local else {
            self.frames[fi].name_generation = self.fresh_name_generation(0)?;
            self.frames[fi].name_bytes.clear();
            self.frames[fi].name_is_null = true;
            return Ok(());
        };
        let mut owned = Vec::new();
        owned
            .try_reserve_exact(
                local
                    .len()
                    .checked_add(1)
                    .ok_or(ModelError::AllocationOverflow)?,
            )
            .map_err(|_| ModelError::AllocationOverflow)?;
        owned.extend_from_slice(local);
        self.frames[fi].name_generation = self.fresh_name_generation(owned.len())?;
        self.frames[fi].name_bytes = owned;
        self.frames[fi].name_is_null = false;
        self.frames[fi].name_pointer = OriginalFrameName::Offset(0);
        if self.fast_tree.enabled {
            self.register_frame_name(key)?;
        }
        Ok(())
    }
    /// LS3DF.dll SHA-256 e211c85009440d6c032f2074d79184f074a9a046574648745c2594b4cef178a6,
    /// RVA 0x1be40, VA 0x1001be40. Upstream static `EnumHelp::I3D_EnumProc`
    /// used by `I3D_frame::LinkTo` (mafia-re ls3df/I3D/frames/I3d_frame.cpp:439-443),
    /// not an evidenced original symbol. The reference annotates this address
    /// as a FUNCTION in LS3DF.dll (code, not data; no Game.exe address is used).
    /// Kind-checked composition over the owned sector scene ring: the native
    /// blind cast trusts the ENUMF_SECTOR filter, the host rejects other kinds
    /// as missing sector records. Success is the native I3DENUMRET_OK path.
    pub fn link_sector_scene_ring(
        &mut self,
        frame: FrameKey,
        scene: Option<crate::scene_ownership::SceneKey>,
    ) -> Result<(), ModelError> {
        if self.state(frame)?.kind != FrameKind::Sector {
            return Err(crate::frame_sector::SectorError::MissingRecord.into());
        }
        self.sector_add_to_scene_ring(crate::scene_ownership::SectorKey(frame), scene)
    }
    /// LS3DF.dll SHA-256 e211c85009440d6c032f2074d79184f074a9a046574648745c2594b4cef178a6,
    /// RVA 0x1be60, VA 0x1001be60. Upstream static `EnumHelp1::I3D_EnumProc`
    /// used by `I3D_frame::LinkTo` (mafia-re ls3df/I3D/frames/I3d_frame.cpp:447-454),
    /// not an evidenced original symbol. Verified reference FUNCTION address in
    /// LS3DF.dll (code, not data). Registration-checked composition over the
    /// owned occluder scene ring; unknown frames keep the native filter
    /// assumption as an explicit host error.
    pub fn link_occluder_scene_ring(
        &mut self,
        frame: FrameKey,
        scene: Option<crate::scene_ownership::SceneKey>,
    ) -> Result<(), ModelError> {
        let key = self.occluder_key(frame)?;
        self.occluder_set_scene_ring(key, scene)
    }
    /// LS3DF.dll SHA-256 e211c85009440d6c032f2074d79184f074a9a046574648745c2594b4cef178a6,
    /// RVA 0x1be80, VA 0x1001be80. Upstream static `EnumHelp2::I3D_EnumProc`
    /// used by `I3D_frame::LinkTo` (mafia-re ls3df/I3D/frames/I3d_frame.cpp:455-462),
    /// not an evidenced original symbol. Verified reference FUNCTION address in
    /// LS3DF.dll (code, not data). Registration-checked composition over the
    /// owned area scene ring; unknown frames keep the native filter assumption
    /// as an explicit host error.
    pub fn link_area_scene_ring(
        &mut self,
        frame: FrameKey,
        scene: Option<crate::scene_ownership::SceneKey>,
    ) -> Result<(), ModelError> {
        let key = self.area_key(frame)?;
        self.area_change_scene_ring(key, scene)
    }
    /// Working name for the LS3DF-inlined `I3D_frame::GetName` read
    /// (mafia-re ls3df/I3D/I3D.h:583-587). No LS3DF FUNCTION address exists
    /// for it: the only out-of-line copy is Game.exe 0x47ad00, which is not
    /// claimed here. Null stored names collapse to empty, like the native
    /// ternary; stored bytes keep C-string (first-zero) semantics.
    pub fn frame_name_or_empty(&self, key: FrameKey) -> Result<&[u8], ModelError> {
        let frame = self.frame(key)?;
        if frame.name_is_null {
            return Ok(b"");
        }
        let bytes = &frame.name_bytes;
        Ok(&bytes[..bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len())])
    }
    /// Working name for the LS3DF-inlined `I3D_frame::GetOrigName` read
    /// (mafia-re ls3df/I3D/I3D.h:589-592). No LS3DF FUNCTION address is
    /// recorded for it at all. A missing original name reads as empty, like
    /// the native null-to-"" ternary; present bytes keep C-string semantics.
    pub fn frame_orig_name_or_empty(&self, key: FrameKey) -> Result<&[u8], ModelError> {
        let frame = self.frame(key)?;
        let Some(original) = frame.original_name_bytes.as_deref() else {
            return Ok(b"");
        };
        Ok(&original[..original
            .iter()
            .position(|&b| b == 0)
            .unwrap_or(original.len())])
    }
    /// Working name for the LS3DF-inlined `I3D_frame::GetProperty` read
    /// (mafia-re ls3df/I3D/I3D.h:625-630, game-build branch). No LS3DF
    /// FUNCTION address exists for it and the reference marks no Game.exe
    /// out-of-line copy either; the setter alone has one (RVA 0x1c700).
    /// An empty store reads as empty, like the native null-to-"" ternary;
    /// stored bytes keep first-NUL C-string semantics.
    pub fn frame_property_or_empty(&self, key: FrameKey) -> Result<&[u8], ModelError> {
        let bytes = &self.frame(key)?.properties;
        Ok(&bytes[..bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len())])
    }
    /// Working name for the LS3DF-inlined `I3D_frame::GetData` read
    /// (mafia-re ls3df/I3D/I3D.h:595-600). No LS3DF FUNCTION address exists
    /// for it and the reference marks no Game.exe out-of-line copy either.
    /// Null reads as word 0 and caller-owned external records read back
    /// verbatim. Actor-backed and opaque records need their native pointer
    /// owner, which this bounded arena does not retain, so they report an
    /// explicit unsupported None instead of an invented word.
    pub fn frame_user_data_word(&self, key: FrameKey) -> Result<Option<u32>, ModelError> {
        Ok(match self.frame(key)?.user_data {
            crate::actor_frames::FrameUserData::Null => Some(0),
            crate::actor_frames::FrameUserData::ExternalRecord(word) => Some(word),
            crate::actor_frames::FrameUserData::ActorRecord(_)
            | crate::actor_frames::FrameUserData::Opaque => None,
        })
    }
    /// Working name for the LS3DF-inlined `I3D_model::GetFileName` read
    /// (mafia-re ls3df/I3D/I3D.h:5078-5082). No LS3DF FUNCTION address
    /// exists for it: the only out-of-line copy is Game.exe 0x47adc0, which
    /// is not claimed here. A model without an Open filename reads as empty,
    /// like the native null-to-"" ternary.
    pub fn model_file_name_or_empty(&self, model: ModelKey) -> Result<&[u8], ModelError> {
        let mi = self.model_index(model)?;
        let Some(key) = self.models[mi].filename else {
            return Ok(b"");
        };
        Ok(self
            .filenames
            .get(key.projection_slot())
            .and_then(Option::as_ref)
            .map(|record| record.bytes())
            .unwrap_or(b""))
    }
    /// Working name for the `m_pOwner` read at +0x10c (mafia-re
    /// ls3df/I3D/I3D.h:672: the model or scene the frame is in). No LS3DF
    /// FUNCTION address exists for a standalone reader: ownership is only
    /// read in place by `DeleteFromOwner` (PC RVA 0x1ab00, already ported).
    /// Reports the live owner without claiming or moving it.
    pub fn frame_owner_of(
        &self,
        key: FrameKey,
    ) -> Result<Option<crate::scene_ownership::FrameOwner>, ModelError> {
        Ok(self.frame(key)?.owner)
    }
    /// Working name for the `renderState[RS_FAST_FIND]` gate read (mafia-re
    /// ls3df/I3D/I3D.h:1337-1340; consumed inline by `SetName`, `SetModelName`,
    /// `LoadImage` and `Duplicate`, PC RVAs 0x1b6f0/0x1b800/0x1d1c0/0x1c5b0).
    /// No LS3DF FUNCTION address exists for a standalone reader. Reports
    /// whether name registrations currently land in the fast tree.
    pub fn fast_find_enabled(&self) -> bool {
        self.fast_tree.enabled
    }
    /// Working name for the `lastDestroyedFrame` global read (mafia-re
    /// ls3df/I3D/frames/I3d_frame.cpp:21; written by the frame destructor,
    /// PC RVA 0x1a9a0, and consumed by the `EnumFrames`/`Update` child
    /// guards). No LS3DF FUNCTION address exists for a standalone reader.
    /// Reports the most recently destroyed frame key, if any.
    pub fn last_destroyed_frame(&self) -> Option<FrameKey> {
        self.last_destroyed_frame
    }
    /// LS3DF.dll SHA-256 e211c85009440d6c032f2074d79184f074a9a046574648745c2594b4cef178a6,
    /// RVA 0x1b3c0. Upstream working name I3D_frame::SetCallback
    /// (mafia-re I3d_frame.cpp:223-234), not an evidenced original symbol.
    /// No Ghidra body in session -> tier contract per the 0x2b830 standard.
    /// Mask 0x1e00 applied before the branch; null clears masked bits only,
    /// non-null stores the token first, then ORs. Token registry lives on
    /// the arena (opaque caller identity, never a host pointer).
    pub fn set_frame_callback(
        &mut self,
        key: FrameKey,
        callback: Option<crate::frame_callback::FrameCallbackToken>,
        flags: u32,
    ) -> Result<(), ModelError> {
        self.frame(key)?;
        self.callbacks
            .set_callback(&mut self.graph, key, callback, flags)
            .map_err(ModelError::Frame)?;
        Ok(())
    }
    /// Current callback token for a frame, if any.
    pub fn frame_callback(
        &self,
        key: FrameKey,
    ) -> Result<Option<crate::frame_callback::FrameCallbackToken>, ModelError> {
        self.frame(key)?;
        Ok(self.callbacks.get(key))
    }
    /// LS3DF.dll SHA-256 e211c85009440d6c032f2074d79184f074a9a046574648745c2594b4cef178a6,
    /// RVA 0x1b600. Upstream working name I3D_frame::OFFD_CountFrames
    /// (mafia-re I3d_frame.cpp:318-326), not an evidenced original symbol.
    /// Ghidra body FUN_1001b600 (114B/11BB/32 insn, sole callee FUN_1001b680,
    /// DAT_100c002c accumulator store/INC/return) -> tier differential.
    /// Seed 1 for root, both subtrees through the shared wrapping int
    /// accumulator (native int wrap = wrapping_add). Traversal follows the
    /// fast-find edges (ff_left/ff_right), not hierarchy links.
    /// Allocation-failure and cycle branches are host-defensive: tree sizes
    /// that could force them are not reachable with test-sized inputs.
    pub fn offd_count_frames(&self, root: FrameKey) -> Result<u32, ModelError> {
        self.frame(root)?;
        let mut acc: u32 = 1;
        if let Some(left) = self.frame(root)?.ff_left {
            self.offd_count_frames_step(left, &mut acc)?;
        }
        if let Some(right) = self.frame(root)?.ff_right {
            self.offd_count_frames_step(right, &mut acc)?;
        }
        Ok(acc)
    }
    /// RVA 0x1b680 OFFD_CountFrames_ step (mafia-re I3d_frame.cpp:330-337):
    /// in-order increment between subtrees (left, self, right). Ghidra body
    /// FUN_1001b680 (40B/6BB/14 insn, self-call + INC + right-loop) -> tier
    /// differential. Helper phase of 0x1b600; iterative to avoid host
    /// recursion limits, order-preserving. Cycle guard is a host
    /// availability boundary (native has none).
    pub(crate) fn offd_count_frames_step(
        &self,
        key: FrameKey,
        acc: &mut u32,
    ) -> Result<(), ModelError> {
        let mut stack: Vec<(FrameKey, bool)> = Vec::new();
        stack
            .try_reserve(self.frames.len())
            .map_err(|_| ModelError::AllocationOverflow)?;
        let mut current = Some(key);
        let mut guard = self
            .frames
            .len()
            .checked_add(1)
            .ok_or(ModelError::AllocationOverflow)?;
        while current.is_some() || !stack.is_empty() {
            while let Some(k) = current {
                if guard == 0 {
                    return Err(ModelError::FastFrame(
                        crate::frame_fast_lookup::FastFrameError::Cycle,
                    ));
                }
                guard -= 1;
                self.frame(k)?;
                stack.push((k, false));
                current = self.frame(k)?.ff_left;
            }
            let (k, _) = stack.pop().ok_or(ModelError::AllocationOverflow)?;
            *acc = acc.wrapping_add(1);
            current = self.frame(k)?.ff_right;
        }
        Ok(())
    }
    /// LS3DF.dll SHA-256 e211c85009440d6c032f2074d79184f074a9a046574648745c2594b4cef178a6,
    /// RVA 0x1b6b0. Upstream working name I3D_frame::
    /// AlphabeticalListOfFrames_ (mafia-re I3d_frame.cpp:341-348), not an
    /// evidenced original symbol. Ghidra body FUN_1001b6b0 (50B/5BB/15 insn,
    /// list-base/cursor data refs, self-call) -> tier differential. In-order
    /// publish (left, self, right); duplicates chained on right edges by
    /// AddToFFTree keep insertion order. Caller-sized buffer: cursor overflow
    /// is an explicit host boundary (native has no check).
    pub fn offd_alphabetical_list(
        &self,
        root: FrameKey,
        out: &mut Vec<FrameKey>,
    ) -> Result<(), ModelError> {
        out.clear();
        let n = self.offd_count_frames(root)? as usize;
        out.try_reserve(n)
            .map_err(|_| ModelError::AllocationOverflow)?;
        let mut stack: Vec<FrameKey> = Vec::new();
        stack
            .try_reserve(self.frames.len())
            .map_err(|_| ModelError::AllocationOverflow)?;
        let mut current = Some(root);
        let mut guard = self
            .frames
            .len()
            .checked_add(1)
            .ok_or(ModelError::AllocationOverflow)?;
        while current.is_some() || !stack.is_empty() {
            while let Some(k) = current {
                if guard == 0 {
                    return Err(ModelError::FastFrame(
                        crate::frame_fast_lookup::FastFrameError::Cycle,
                    ));
                }
                guard -= 1;
                self.frame(k)?;
                stack.push(k);
                current = self.frame(k)?.ff_left;
            }
            let k = stack.pop().ok_or(ModelError::AllocationOverflow)?;
            if out.len() >= n {
                return Err(ModelError::AllocationOverflow);
            }
            out.push(k);
            current = self.frame(k)?.ff_right;
        }
        Ok(())
    }
    /// LS3DF.dll SHA-256 e211c85009440d6c032f2074d79184f074a9a046574648745c2594b4cef178a6,
    /// RVA 0x33bf0. Upstream working name duplicateChildren
    /// (mafia-re I3d_model.cpp:306-350), not an evidenced original symbol.
    /// Ghidra body FUN_10033bf0 (534B, 161 insn, 30 BB, dst/src walk,
    /// AddChild/DBuild/GetTarget/new[] callees) -> tier differential.
    /// Order-exact: first-child/sibling snapshot walk; FRAME_MODEL(9)
    /// whole-subtree silent skip; driver CreateVisual(t=1)/CreateFrame
    /// otherwise with the 0x80000002 word on null (host
    /// AllocationOverflow); per-frame Duplicate (0x1c5b0 reuse) with
    /// failure prefix and no rollback (a failed fresh dup keeps its single
    /// creation reference ownerless, as the native leak); TARGET-flag
    /// (0x4000) live-owner queue; AddChild(=link)->AddFrame->Release via
    /// link_frame+add_frame+release; recursion, then single-mesh derived
    /// rebuild for dups with admitted visuals (bufferless dups skip — see
    /// above), and only then the recursion error check (a failed subtree
    /// still runs DBuild when admitted, as observed). Host recursion mirrors the native
    /// unbounded recursion (no artificial depth bound). Kind coverage is a
    /// host availability boundary (see create_live_duplicate_frame).
    pub fn duplicate_live_children(
        &mut self,
        model: ModelKey,
        dst: FrameKey,
        src: FrameKey,
    ) -> Result<LiveDuplicateQueues, ModelError> {
        self.model(model)?;
        self.frame(dst)?;
        self.frame(src)?;
        // Host boundary: copying a hierarchy onto itself would walk live
        // links into its own dups (native hangs/OOMs on the live re-read).
        if dst == src {
            return Err(ModelError::OriginalModelOpenUnavailable(
                "live children self-duplication",
            ));
        }
        let mut children = Vec::new();
        let mut next = self.links(src)?.child;
        while let Some(key) = next {
            children
                // Host-defensive: untestable at test sizes (native OOM analog).
                .try_reserve(1)
                .map_err(|_| ModelError::AllocationOverflow)?;
            children.push(key);
            next = self.links(key)?.next;
        }
        let mut queues = LiveDuplicateQueues::default();
        for child in children {
            if self.state(child)?.kind == FrameKind::Model {
                continue;
            }
            let dup = self.create_live_duplicate_frame(child)?;
            self.duplicate_frame(dup, child)?;
            self.copy_live_duplicate_derived(dup, child)?;
            if self.state(child)?.kind == FrameKind::Target {
                self.graph
                    .register_target(dup, crate::target_state::I3dTargetState::default())?;
            }
            if self.state(child)?.flags & 0x4000 != 0 {
                // Native queues GetTarget(frm) unconditionally and relinks by
                // original name (silent skip only on genuine absence). A
                // memberless flagged child therefore queues against its own
                // dup: the relink loop resolves the dup by its copied orig
                // name, mirroring the native by-name outcome.
                let owner = self.graph.first_target_owner(child)?.unwrap_or(dup);
                queues
                    // Host-defensive: untestable at test sizes (native OOM analog).
                    .targets
                    .try_reserve(1)
                    .map_err(|_| ModelError::AllocationOverflow)?;
                queues.targets.push((owner, dup));
            }
            self.link_frame(dup, Some(dst), 0)?;
            self.add_frame(model, dup)?;
            self.release(dup)?;
            let nested = self.duplicate_live_children(model, dup, child);
            if self.state(child)?.kind == FrameKind::Singlemesh
                && self.frames[self.frame_index(dup)?]
                    .object_resources
                    .is_some()
            {
                // Native DBuild for single-mesh/singlemorph visuals; runs
                // before the recursion error check, even on failure.
                // Bufferless dups (no admitted object_resources) skip: manager
                // blocks are a loader contract, not record state — the exact
                // native pose-field set for the refresh path stays OPEN.
                self.refresh_owned_singlemesh_pose(dup)?;
            }
            let nested_queues = nested?;
            queues
                .targets
                // Host-defensive: untestable at test sizes (native OOM analog).
                .try_reserve(nested_queues.targets.len())
                .map_err(|_| ModelError::AllocationOverflow)?;
            queues.targets.extend(nested_queues.targets);
        }
        Ok(queues)
    }
    /// Driver-create projection for one live duplicate. Kinds without live
    /// constructors report OriginalModelOpenUnavailable (native would
    /// duplicate them via the driver) — a host availability boundary.
    pub(crate) fn create_live_duplicate_frame(
        &mut self,
        src: FrameKey,
    ) -> Result<FrameKey, ModelError> {
        let kind = self.state(src)?.kind;
        let state = match kind {
            FrameKind::Mesh => I3dFrameState::mesh(),
            FrameKind::Singlemesh => {
                let mut state = I3dFrameState::mesh();
                state.kind = FrameKind::Singlemesh;
                state
            }
            FrameKind::Lensflare => I3dFrameState::lensflare(),
            FrameKind::Dummy => I3dFrameState::dummy(),
            FrameKind::Joint => I3dFrameState::joint(),
            FrameKind::Target => I3dFrameState::target(),
            FrameKind::Sound => I3dFrameState::sound(),
            FrameKind::Model => {
                return Err(ModelError::OriginalModelOpenUnavailable(
                    "live duplicate must skip model children before creation",
                ));
            }
            FrameKind::Camera
            | FrameKind::Occluder
            | FrameKind::Scene
            | FrameKind::Sector
            | FrameKind::Projector
            | FrameKind::Light
            | FrameKind::Area => {
                return Err(ModelError::OriginalModelOpenUnavailable(
                    "live duplicate of frame kind without live constructor",
                ));
            }
        };
        self.insert(state, None, Vec::new(), Vec::new(), None)
    }
    /// Derived (non-common) duplicate projection for one live copy: the
    /// visual half of `dup->Duplicate(frm)` that `duplicate_frame` (0x1c5b0,
    /// common words only) does not cover. Billboard orientation and morph
    /// records are cloned; object instances share storage through the owner
    /// (as duplicate_pristine_cache_model). Lensflare glow materials stay
    /// pending: a present material list is an explicit boundary error
    /// rather than a cloned refcount.
    pub(crate) fn copy_live_duplicate_derived(
        &mut self,
        dup: FrameKey,
        src: FrameKey,
    ) -> Result<(), ModelError> {
        let si = self.frame_index(src)?;
        let di = self.frame_index(dup)?;
        self.frames[di].billboard = self.frames[si].billboard;
        self.frames[di].morph = self.frames[si]
            .morph
            .as_ref()
            .map(|m| m.duplicate())
            .transpose()?;
        if self.frames[si].lensflare_materials.is_some() {
            return Err(ModelError::OriginalModelOpenUnavailable(
                "live duplicate of lensflare glow materials",
            ));
        }
        if let Some(original) = self.frames[si].object_resources {
            let object = if self.frames[si].billboard.is_some() {
                self.visual_resource_owner_mut()?
                    .load_billboard_instance(original)
            } else if self.frames[si].morph.is_some() {
                self.visual_resource_owner_mut()?
                    .load_morph_instance(original)
            } else if self.state(src)?.kind == FrameKind::Singlemesh {
                self.visual_resource_owner_mut()?
                    .load_singlemesh_instance(original)
            } else {
                self.visual_resource_owner_mut()?
                    .load_plain_instance(original)
            }
            .map_err(ModelError::LoadedVisual)?;
            self.frames[di].object_resources = Some(object);
            self.frames[di].visual_bounds = self.frames[si].visual_bounds;
            self.graph.discard_hr_bound_vol(dup)?;
        }
        Ok(())
    }
    /// LS3DF.dll SHA-256 e211c85009440d6c032f2074d79184f074a9a046574648745c2594b4cef178a6,
    /// RVA 0x33fd0. Upstream working name I3D_model::Duplicate
    /// (mafia-re I3d_model.cpp:412-422), not an evidenced original symbol.
    /// Ghidra body FUN_10033fd0 (59B, 24 insn, 6 BB, sole callee 0x1c5b0,
    /// 0x80000007 null limb, [this+0xb4] dispatch) -> tier differential.
    /// Order-exact: I3D_frame::Duplicate first via duplicate_frame (its
    /// error returns verbatim); model dispatch reads the SOURCE kind
    /// (FrameKind::Model, native 9) and tails to DuplicateHierarchy
    /// (contract 0x33e10 reuse); otherwise the common-copy status returns
    /// unchanged. The null-frame limb has no projection (typed keys cannot
    /// spell null — documented, not silently dropped).
    pub fn duplicate_model_frame(
        &mut self,
        dst_model: ModelKey,
        src: FrameKey,
    ) -> Result<(), ModelError> {
        self.model(dst_model)?;
        let dst = self.model(dst_model)?.key.root();
        self.duplicate_frame(dst, src)?;
        if self.state(src)?.kind != FrameKind::Model {
            return Ok(());
        }
        let src_model = self.model_by_root(src)?;
        self.duplicate_live_hierarchy(dst_model, src_model)
    }
    /// Host model lookup for a hierarchy root. Native casts the model frame
    /// pointer; the arena keeps models separately, so scan membership. A
    /// model root without an owning model is an explicit boundary.
    pub(crate) fn model_by_root(&self, root: FrameKey) -> Result<ModelKey, ModelError> {
        self.models
            .iter()
            .find(|model| model.key.root() == root)
            .map(|model| model.key)
            .ok_or(ModelError::OriginalModelOpenUnavailable(
                "duplicate source model root without owning model",
            ))
    }
    /// LS3DF.dll SHA-256 e211c85009440d6c032f2074d79184f074a9a046574648745c2594b4cef178a6,
    /// RVA 0x33e10. Upstream working name I3D_model::DuplicateHierarchy
    /// (mafia-re I3d_model.cpp:356-408), not an evidenced original symbol.
    /// No Ghidra body in session (LAB_10033e10 only) -> tier contract per
    /// the 0x2b830 standard. Order-exact: Close destination; share the
    /// filename reference; fast-find save/off/restore even on failure;
    /// duplicate_live_children (differential 0x33bf0 reuse) with the failure
    /// prefix (SetName/target/Update/animation skipped, fast-find still
    /// restored); the saved SetName status (propagate_model_name reuse) is
    /// returned at the end, NOT the later calls' statuses; target relink by
    /// original name with silent skip when missing; shadow re-aim is an
    /// empty projection (no Shadow kind); Update root; slot-0 animation
    /// suffix (no-op when the source controller is absent). Self-duplication
    /// is a host boundary error (native would empty the model while Close
    /// retains externally held members with live links that must not be
    /// re-walked).
    pub fn duplicate_live_hierarchy(
        &mut self,
        destination: ModelKey,
        source: ModelKey,
    ) -> Result<(), ModelError> {
        self.model(destination)?;
        self.model(source)?;
        if destination == source {
            return Err(ModelError::OriginalModelOpenUnavailable(
                "live hierarchy self-duplication",
            ));
        }
        let (dst_root, src_root) = (
            self.model(destination)?.key.root(),
            self.model(source)?.key.root(),
        );
        self.close(destination)?;
        self.copy_model_filename_reference(destination, source)?;
        let fast_find = self.fast_tree.enabled;
        self.fast_tree.enabled = false;
        let children = self.duplicate_live_children(destination, dst_root, src_root);
        self.fast_tree.enabled = fast_find;
        let queues = children?;
        let saved = self.propagate_model_name(destination);
        for (owner, member) in queues.targets {
            let original = self
                .frame(owner)?
                .original_name_bytes
                .as_ref()
                .cloned()
                .ok_or(ModelError::UnavailableOriginalName(owner))?;
            let mut target = None;
            for &candidate in &self.model(destination)?.frames {
                if self.frame(candidate)?.original_name_bytes.as_deref()
                    == Some(original.as_slice())
                {
                    target = Some(candidate);
                    break;
                }
            }
            if let Some(target) = target {
                // Host strictness: relinking needs registered target state,
                // which only Target-kind dups carry (register_target runs on
                // Target copies). Non-target queue entries (synthetic
                // flag-only inputs) skip instead of failing the hierarchy;
                // real flagged targets always carry state (proven by the
                // close-first test below).
                if self.graph.target_state(target).is_ok() {
                    self.graph.add_duplicate_target_member(target, member)?;
                }
            }
        }
        self.update_frame(dst_root)?;
        self.duplicate_cache_animation(destination, source)?;
        saved
    }
    /// LS3DF.dll SHA-256 e211c85009440d6c032f2074d79184f074a9a046574648745c2594b4cef178a6,
    /// RVA 0x1c700. Upstream working name I3D_frame::SetProperty
    /// (mafia-re I3d_frame.cpp:834-851), not an evidenced original symbol.
    /// No Ghidra body in session -> tier contract per the 0x2b830 standard.
    /// Delete-first; null/empty publish empty (host NULL); else fallible
    /// len+1 intake with exact-byte copy (strlen truncation at first NUL).
    /// No tree/flag effects. OOM publishes empty + AllocationOverflow
    /// (native NULL + 0x80000002 word path). The failure branch is
    /// host-defensive: test-sized inputs cannot force try_reserve_exact
    /// to fail on a 64-bit host.
    pub fn set_frame_property(
        &mut self,
        key: FrameKey,
        prop: Option<&[u8]>,
    ) -> Result<(), ModelError> {
        let fi = self.frame_index(key)?;
        // delete[] first: always drop the old payload before any early return.
        self.frames[fi].properties = Vec::new();
        let Some(p) = prop else { return Ok(()) };
        let len = p.iter().position(|&b| b == 0).unwrap_or(p.len());
        if len == 0 {
            return Ok(());
        }
        let size = len.checked_add(1).ok_or(ModelError::AllocationOverflow)?;
        let mut owned = Vec::new();
        owned
            .try_reserve_exact(size)
            .map_err(|_| ModelError::AllocationOverflow)?;
        owned.extend_from_slice(&p[..len]);
        self.frames[fi].properties = owned;
        Ok(())
    }
    /// LS3DF.dll SHA-256 e211c85009440d6c032f2074d79184f074a9a046574648745c2594b4cef178a6,
    /// RVA 0x335a0 Open filename tail (mafia-re I3d_model.cpp:54-78).
    /// Ghidra body FUN_100335a0 (211B/75 insn, Close/LoadHierarchy/OOM/
    /// SetName callees) -> tier differential. This tail covers only the
    /// post-load filename publish (native strlen+1+4 alloc with the
    /// 0x80000002 word path, refcount-1 descriptor, byte copy) and the
    /// conditional SetName() (empty GetName -> I3D_OK, else propagate).
    /// Close/load/fast-find save-restore live in the caller
    /// (open_original_static_profile); never re-claimed here. The caller
    /// gates fast-find/SetName on its pre-load `named` flag while this tail
    /// re-reads GetName post-load: equivalent in practice because the load
    /// preserves the root name (Close-then-load never renames the root).
    /// AllocationOverflow maps to NativeModelOpenResult(0x80000002);
    /// a pre-owned filename stays FilenameAlreadyOwned (host ordering —
    /// native always Closes first, so no word exists for it).
    pub fn finish_original_model_open(
        &mut self,
        model: ModelKey,
        name: &[u8],
    ) -> Result<u32, ModelError> {
        self.allocate_model_filename(model, name)
            .map_err(|error| match error {
                ModelError::AllocationOverflow => ModelError::NativeModelOpenResult(0x80000002),
                other => other,
            })?;
        if self.frame(model.root())?.name_bytes.is_empty() {
            return Ok(0);
        }
        self.propagate_model_name(model)
            .map_err(|error| match error {
                ModelError::AllocationOverflow => ModelError::NativeModelOpenResult(0x80000002),
                other => other,
            })?;
        Ok(0)
    }
    /// LS3DF.dll SHA-256 e211c85009440d6c032f2074d79184f074a9a046574648745c2594b4cef178a6,
    /// RVA 0x33b30 SetName(name) (mafia-re I3d_model.cpp:273-279).
    /// Upstream working name, not an evidenced original symbol. No Ghidra
    /// body in session -> tier contract per the 0x2b830 standard.
    /// Order-exact: frame rename first (allocator/registration inside
    /// SetName), propagate second; a negative frame word returns
    /// immediately with the root rename retained (prefix kept).
    pub fn rename_original_model(
        &mut self,
        model: ModelKey,
        name: Option<&[u8]>,
    ) -> Result<(), ModelError> {
        self.model(model)?;
        let root = model.root();
        self.set_frame_name(root, name)?;
        self.propagate_model_name(model)
    }
    /// Host-supplied LS3DF driver timeline. Publication is lazy: no material
    /// clocks or CRT random values are consumed until a channel is accessed.
    pub fn set_material_driver_time(&mut self, time: i32) -> Result<(), ModelError> {
        if let Some(owner) = self.loaded_visual_resources.as_mut() {
            owner
                .set_material_driver_time(time)
                .map_err(ModelError::LoadedVisual)?;
        }
        self.material_driver_time = time;
        Ok(())
    }
    pub(crate) fn access_material_texture(
        &mut self,
        key: crate::visual_resources::MaterialKey,
    ) -> Result<Option<crate::visual_resources::TextureKey>, ModelError> {
        self.loaded_visual_resources
            .as_mut()
            .ok_or(ModelError::LoadedVisual(
                crate::loaded_visual_resources::LoadedVisualError::Backend(
                    "material owner unavailable",
                ),
            ))?
            .access_material_texture(key, &mut self.light_random)
            .map_err(ModelError::LoadedVisual)
    }
    pub fn loaded_visual_resources(
        &self,
    ) -> Option<&crate::loaded_visual_resources::LoadedVisualResources> {
        self.loaded_visual_resources.as_ref()
    }
    pub(crate) fn loaded_visual_resources_mut(
        &mut self,
    ) -> Option<&mut crate::loaded_visual_resources::LoadedVisualResources> {
        self.loaded_visual_resources.as_mut()
    }
    /// Borrow the glow records and their source materials from the live frame
    /// owner. Model duplication shares immutable source backing through Arc;
    /// frame destruction drops that reference after its own graph membership.
    pub fn lensflare_source(
        &self,
        key: FrameKey,
    ) -> Result<(&lhr_assets::LensflareRecord, &[lhr_assets::Material]), ModelError> {
        if self.state(key)?.kind != FrameKind::Lensflare {
            return Err(ModelError::VisualBoundsUnavailable(key));
        }
        let frame = self.frame(key)?;
        let source = frame
            .source
            .as_ref()
            .ok_or(ModelError::VisualBoundsUnavailable(key))?;
        let index = frame
            .source_index
            .ok_or(ModelError::VisualBoundsUnavailable(key))?;
        let record = source.frames[index]
            .lensflare
            .as_ref()
            .ok_or(ModelError::VisualBoundsUnavailable(key))?;
        Ok((record, &source.materials))
    }
    pub(crate) fn visual_resource_owner_mut(
        &mut self,
    ) -> Result<&mut crate::loaded_visual_resources::LoadedVisualResources, ModelError> {
        if self.loaded_visual_resources.is_none() {
            self.loaded_visual_resources = Some(
                crate::loaded_visual_resources::LoadedVisualResources::new()
                    .map_err(ModelError::LoadedVisual)?,
            );
            self.loaded_visual_resources
                .as_mut()
                .unwrap()
                .set_material_driver_time(self.material_driver_time)
                .map_err(ModelError::LoadedVisual)?;
        }
        Ok(self.loaded_visual_resources.as_mut().unwrap())
    }
    /// The live plain-object resource identity attached to this frame.
    pub fn frame_object_resources(
        &self,
        key: FrameKey,
    ) -> Result<Option<crate::i3d_object::ObjectResourceKey>, ModelError> {
        Ok(self.frame(key)?.object_resources)
    }
    /// Actual OBJ_ class word written by plain-object constructor367b0 at+1d4.
    /// A live canonical plain-object resource identity proves this class; the
    /// 4DS visual ordinal is not the native FourCC and is never substituted.
    pub(crate) fn plain_object_visual_type(&self, key: FrameKey) -> Result<u32, ModelError> {
        if self.state(key)?.kind != FrameKind::Mesh {
            return Err(ModelError::OriginalModelOpenUnavailable(
                "plain object class witness unavailable",
            ));
        }
        let object = self
            .frame(key)?
            .object_resources
            .ok_or(ModelError::VisualBoundsUnavailable(key))?;
        let visual_type = self
            .loaded_visual_resources
            .as_ref()
            .ok_or(ModelError::VisualBoundsUnavailable(key))?
            .objects()
            .object(object)
            .map_err(|_| ModelError::VisualBoundsUnavailable(key))?
            .visual_type();
        if visual_type != crate::i3d_object::ObjectVisualType::Plain {
            return Err(ModelError::OriginalModelOpenUnavailable(
                "plain object class witness unavailable for derived visual",
            ));
        }
        Ok(0x5f4a424f)
    }
    /// Original object SetMesh (PC RVA 0x368e0), including same-pointer bound
    /// recopy and the null-mesh constructor bounds. Resource replacement owns
    /// its LOD/mesh effects; this operation does not invalidate frame caches.
    pub fn set_frame_mesh(
        &mut self,
        key: FrameKey,
        mesh: Option<crate::visual_resources::MeshObjectKey>,
        preserve_lods: bool,
    ) -> Result<(), ModelError> {
        let index = self.frame_index(key)?;
        let object = self.frames[index]
            .object_resources
            .ok_or(ModelError::VisualBoundsUnavailable(key))?;
        let copy_bounds = self.state(key)?.visual_flags & 0x40 == 0;
        let owner = self
            .loaded_visual_resources
            .as_mut()
            .ok_or(ModelError::VisualBoundsUnavailable(key))?;
        let old = owner
            .object_mesh(object)
            .map_err(ModelError::LoadedVisual)?;
        owner
            .set_object_mesh(object, mesh, preserve_lods)
            .map_err(ModelError::LoadedVisual)?;
        if old == mesh && mesh.is_none() {
            return Ok(());
        }
        if let Some(mesh) = mesh {
            if copy_bounds {
                // A host-unavailable source bound must not leave the previous
                // mesh's box usable after the reference replacement succeeded.
                self.frames[index].visual_bounds = None;
                self.frames[index].visual_bounds =
                    Some(owner.mesh_bounds(mesh).map_err(ModelError::LoadedVisual)?);
            }
        } else {
            self.frames[index].visual_bounds =
                Some(crate::mesh_bounds::MeshBoundVolume::CONSTRUCTOR);
        }
        Ok(())
    }
    /// Load an independently owned CPU texture reference into the same storage
    /// used by this arena's materials. The caller must release that reference.
    pub fn load_cpu_texture(
        &mut self,
        installation: &lhr_assets::Installation,
        name: &str,
    ) -> Result<crate::visual_resources::TextureKey, ModelError> {
        self.visual_resource_owner_mut()?
            .load_cpu_texture(installation, name)
            .map_err(ModelError::LoadedVisual)
    }
    pub fn retain_cpu_texture(
        &mut self,
        texture: crate::visual_resources::TextureKey,
    ) -> Result<(), ModelError> {
        self.visual_resource_owner_mut()?
            .retain_cpu_texture(texture)
            .map_err(ModelError::LoadedVisual)
    }
    pub fn release_cpu_texture(
        &mut self,
        texture: crate::visual_resources::TextureKey,
    ) -> Result<(), ModelError> {
        self.visual_resource_owner_mut()?
            .release_cpu_texture(texture)
            .map_err(ModelError::LoadedVisual)
    }
    /// Host materialization of actual CPU vertex/index/texture ownership into
    /// the original plain ObjectResources lifecycle. Completed bindings remain
    /// owned on error. Original Create/worker/upload and GPU rendering are not
    /// implemented by this adapter; unsupported derived subtypes stay closed.
    /// Historical entry name: explicit dispatch admits plain objects and the
    /// bounded unconstructed LitObject constructor. Canonical owner subtype
    /// remains distinct throughout class witnesses, rendering and teardown.
    pub fn load_plain_visual_resources(
        &mut self,
        model: ModelKey,
        installation: &lhr_assets::Installation,
    ) -> Result<(), ModelError> {
        let mi = self.model_index(model)?;
        if self.models[mi].closing {
            return Err(ModelError::CloseIncomplete(model));
        }
        let table = crate::loaded_visual_resources::ModelMaterialTableKey::for_model(model);
        if self.loaded_visual_resources.is_none() {
            self.loaded_visual_resources = Some(
                crate::loaded_visual_resources::LoadedVisualResources::new()
                    .map_err(ModelError::LoadedVisual)?,
            );
            self.loaded_visual_resources
                .as_mut()
                .unwrap()
                .set_material_driver_time(self.material_driver_time)
                .map_err(ModelError::LoadedVisual)?;
        }
        self.loaded_visual_resources
            .as_mut()
            .unwrap()
            .begin_material_table(table)
            .map_err(ModelError::LoadedVisual)?;
        let result = self.load_plain_visual_resources_inner(model, installation);
        let released = self
            .loaded_visual_resources
            .as_mut()
            .unwrap()
            .finish_material_table(table)
            .map_err(ModelError::LoadedVisual);
        match (result, released) {
            (Err(error), _) => Err(error),
            (Ok(()), Err(error)) => Err(error),
            (Ok(()), Ok(())) => Ok(()),
        }
    }
    fn load_plain_visual_resources_inner(
        &mut self,
        model: ModelKey,
        installation: &lhr_assets::Installation,
    ) -> Result<(), ModelError> {
        let mi = self.model_index(model)?;
        if self.models[mi].closing {
            return Err(ModelError::CloseIncomplete(model));
        }
        if self.loaded_visual_resources.is_none() {
            self.loaded_visual_resources = Some(
                crate::loaded_visual_resources::LoadedVisualResources::new()
                    .map_err(ModelError::LoadedVisual)?,
            );
            self.loaded_visual_resources
                .as_mut()
                .unwrap()
                .set_material_driver_time(self.material_driver_time)
                .map_err(ModelError::LoadedVisual)?;
        }
        if self
            .loaded_visual_resources
            .as_ref()
            .unwrap()
            .has_incomplete_admission()
        {
            return Err(ModelError::LoadedVisual(
                crate::loaded_visual_resources::LoadedVisualError::IncompleteAdmission,
            ));
        }
        for index in 0..self.models[mi].frames.len() {
            let key = self.models[mi].frames[index];
            if self.state(key)?.kind == FrameKind::Lensflare {
                let fi = self.frame_index(key)?;
                let source = self.frames[fi]
                    .source
                    .as_ref()
                    .cloned()
                    .ok_or(ModelError::VisualBoundsUnavailable(key))?;
                let source_index = self.frames[fi]
                    .source_index
                    .ok_or(ModelError::VisualBoundsUnavailable(key))?;
                let record = source.frames[source_index]
                    .lensflare
                    .as_ref()
                    .ok_or(ModelError::VisualBoundsUnavailable(key))?;
                let start = self.frames[fi]
                    .lensflare_materials
                    .as_ref()
                    .map_or(0, Vec::len);
                self.frames[fi]
                    .lensflare_materials
                    .get_or_insert_with(Vec::new);
                for glow in &record.glows[start..] {
                    if self.frames[fi]
                        .lensflare_materials
                        .as_mut()
                        .unwrap()
                        .try_reserve(1)
                        .is_err()
                    {
                        self.loaded_visual_resources
                            .as_mut()
                            .unwrap()
                            .mark_incomplete_admission();
                        return Err(ModelError::AllocationOverflow);
                    }
                    let admitted = self
                        .loaded_visual_resources
                        .as_mut()
                        .unwrap()
                        .admit_lensflare_glow_material(&source, glow.material, installation);
                    let material = match admitted {
                        Ok(material) => material,
                        Err(error) => {
                            self.loaded_visual_resources
                                .as_mut()
                                .unwrap()
                                .mark_incomplete_admission();
                            return Err(ModelError::LoadedVisual(error));
                        }
                    };
                    self.frames[fi]
                        .lensflare_materials
                        .as_mut()
                        .unwrap()
                        .push(material);
                }
                continue;
            }
            if !matches!(
                self.state(key)?.kind,
                FrameKind::Mesh | FrameKind::Singlemesh
            ) {
                continue;
            }
            let fi = self.frame_index(key)?;
            if self.frames[fi].object_resources.is_some() {
                continue;
            }
            let source = self.frames[fi]
                .source
                .as_ref()
                .cloned()
                .ok_or(ModelError::VisualBoundsUnavailable(key))?;
            let source_index = self.frames[fi]
                .source_index
                .ok_or(ModelError::VisualBoundsUnavailable(key))?;
            if source.frames[source_index].visual == Some(1)
                && source.frames[source_index].instance.is_some()
            {
                return Err(ModelError::LoadedVisual(
                    crate::loaded_visual_resources::LoadedVisualError::Backend(
                        "lit instance derived ownership unavailable",
                    ),
                ));
            }
            let instance_object = if let Some(original_index) = source.frames[source_index].instance
            {
                if original_index >= source_index {
                    return Err(ModelError::InvalidParent {
                        index: source_index,
                        parent: original_index,
                    });
                }
                Some(
                    self.frames
                        .iter()
                        .find(|frame| {
                            frame.alive
                                && frame.source_index == Some(original_index)
                                && frame.owner == Some(model.into())
                                && frame
                                    .source
                                    .as_ref()
                                    .is_some_and(|other| Arc::ptr_eq(other, &source))
                        })
                        .and_then(|frame| frame.object_resources)
                        .ok_or(ModelError::VisualBoundsUnavailable(key))?,
                )
            } else {
                None
            };
            self.frames[fi].visual_admission_attempted = true;
            let admission = {
                let owner = self.loaded_visual_resources.as_mut().unwrap();
                if let Some(original) = instance_object {
                    if source.frames[source_index].visual == Some(5) {
                        owner.load_morph_mesh_instance(original)
                    } else if source.frames[source_index].visual == Some(4) {
                        owner.load_billboard_mesh_instance(original)
                    } else {
                        owner.load_plain_instance(original)
                    }
                } else if source.frames[source_index].visual == Some(1) {
                    owner.load_unconstructed_lit_object(&source, source_index, installation)
                } else if matches!(source.frames[source_index].visual, Some(2 | 3)) {
                    owner.load_singlemesh_source(&source, source_index, installation)
                } else if source.frames[source_index].visual == Some(5) {
                    owner.load_morph_source(&source, source_index, installation)
                } else if source.frames[source_index].visual == Some(4) {
                    owner.load_billboard_source(&source, source_index, installation)
                } else {
                    owner.load_plain_object(&source, source_index, installation)
                }
            };
            let object = match admission {
                Ok(object) => object,
                Err(error) => {
                    // Native LoadImage can fail after constructing an object
                    // and retain its mesh/material prefix for derived Close.
                    // A pre-construction failure leaves the empty visual
                    // constructor for the narrow admission guard above.
                    if let Some(partial) = self
                        .loaded_visual_resources
                        .as_mut()
                        .unwrap()
                        .take_interrupted_object()
                    {
                        self.frames[fi].object_resources = Some(partial);
                    }
                    return Err(ModelError::LoadedVisual(error));
                }
            };
            // Store the owned object before a later bound projection can fail.
            self.frames[fi].object_resources = Some(object);
            let post_load = (|| -> Result<(), ModelError> {
                if source.frames[source_index].visual == Some(4) {
                    self.frames[fi]
                        .billboard
                        .as_mut()
                        .ok_or(ModelError::VisualBoundsUnavailable(key))?
                        .apply_load_suffix();
                }
                if self.state(key)?.kind == FrameKind::Singlemesh
                    && self.models[mi].skin_pose.is_none()
                {
                    let keys = self.models[mi].frames.clone();
                    let mut morphs = source
                        .frames
                        .iter()
                        .map(|frame| {
                            if frame.visual == Some(3) {
                                MorphPose::from_frame(frame)
                                    .map(Some)
                                    .map_err(ModelError::SkinPose)
                            } else {
                                Ok(None)
                            }
                        })
                        .collect::<Result<Vec<_>, _>>()?;
                    let pose = SinglemeshPose::build(&source, &keys, &mut self.graph, &mut morphs)
                        .map_err(ModelError::SkinPose)?;
                    self.models[mi].morph_poses = morphs;
                    self.models[mi].skin_pose = Some(pose);
                }
                let bounds = self
                    .loaded_visual_resources
                    .as_ref()
                    .unwrap()
                    .object_bounds(object)
                    .map_err(ModelError::LoadedVisual)?;
                // SetMesh368e0 copies the mesh bound volume unless flag0x40 locks it.
                // Fresh visual bounds carry the constructor sentinels until copied.
                let source_frame = &source.frames[source_index];
                let inherited_bound = if source_frame.visual == Some(4) {
                    billboard::cube_local_bound(bounds)
                } else if self.state(key)?.kind == FrameKind::Singlemesh
                    || source_frame.visual == Some(5)
                {
                    if let Some(definition) = source_frame
                        .morph
                        .as_ref()
                        .and_then(|m| m.definition.as_ref())
                    {
                        let words = definition.trailer_words;
                        crate::mesh_bounds::MeshBoundVolume {
                            bbox: [
                                [
                                    f32::from_bits(words[0]),
                                    f32::from_bits(words[1]),
                                    f32::from_bits(words[2]),
                                ],
                                [
                                    f32::from_bits(words[3]),
                                    f32::from_bits(words[4]),
                                    f32::from_bits(words[5]),
                                ],
                            ],
                            center: [
                                f32::from_bits(words[6]),
                                f32::from_bits(words[7]),
                                f32::from_bits(words[8]),
                            ],
                            radius: f32::from_bits(words[9]),
                        }
                    } else if source_frame.visual == Some(5) {
                        bounds
                    } else {
                        let volume = self.graph.singlemesh_bound_volume(key)?;
                        crate::mesh_bounds::MeshBoundVolume {
                            bbox: [volume.bbox.min, volume.bbox.max],
                            center: volume.center,
                            radius: volume.radius,
                        }
                    }
                } else {
                    bounds
                };
                self.frames[fi].visual_bounds = Some(
                    if self.state(key)?.visual_flags & 0x40 == 0 || source_frame.visual == Some(5) {
                        inherited_bound
                    } else {
                        crate::mesh_bounds::MeshBoundVolume::CONSTRUCTOR
                    },
                );
                self.graph.discard_hr_bound_vol(key)?;
                Ok(())
            })();
            if post_load.is_err() {
                self.loaded_visual_resources
                    .as_mut()
                    .unwrap()
                    .mark_incomplete_admission();
            }
            post_load?;
        }
        Ok(())
    }
    /// Explicit manager-cache reclamation used after object/scene releases.
    /// Object deletion itself frees its blocks while shared arrays stay cached.
    pub fn reclaim_unused_visual_vertices(&mut self) -> Result<(), ModelError> {
        if let Some(owner) = &mut self.loaded_visual_resources {
            owner
                .reclaim_unused_vertices()
                .map_err(ModelError::LoadedVisual)?;
        }
        Ok(())
    }
    pub fn reclaim_unused_visual_indices(&mut self) -> Result<(), ModelError> {
        if let Some(owner) = &mut self.loaded_visual_resources {
            owner
                .reclaim_unused_indices()
                .map_err(ModelError::LoadedVisual)?;
        }
        Ok(())
    }
    pub fn reclaim_unused_visual_buffers(&mut self) -> Result<(), ModelError> {
        self.reclaim_unused_visual_vertices()?;
        self.reclaim_unused_visual_indices()
    }
    /// Execute only the two loaded-resource maintenance stages of Scene Close.
    /// This is not a complete SceneCloseBackend: all other effects remain explicit
    /// boundaries, as does a scene without an installed loaded-resource owner.
    pub fn apply_scene_loaded_resource_effect(
        &mut self,
        scene: crate::scene_ownership::SceneKey,
        effect: crate::scene_ownership::SceneCloseEffect,
    ) -> Result<(), ModelError> {
        use crate::scene_ownership::{SceneCloseEffect, SceneOwnerError};
        self.scene(scene)?;
        if !matches!(
            effect,
            SceneCloseEffect::FreeUnusedVertexBuffers | SceneCloseEffect::FreeUnusedIndexBuffers
        ) {
            return Err(SceneOwnerError::BackendUnavailable(effect).into());
        }
        let owner = self
            .loaded_visual_resources
            .as_mut()
            .ok_or(SceneOwnerError::BackendUnavailable(effect))?;
        match effect {
            SceneCloseEffect::FreeUnusedVertexBuffers => owner.reclaim_unused_vertices(),
            SceneCloseEffect::FreeUnusedIndexBuffers => owner.reclaim_unused_indices(),
            _ => unreachable!(),
        }
        .map_err(ModelError::LoadedVisual)
    }
    /// Refuses Release of frames whose derived cleanup has no owner here.
    /// An emitor that holds a mesh, elements, a scene tick-list slot or work
    /// handed to an emission backend is retired only after its caller runs
    /// `destroy_emitor_derived`; the native destructor that does this inside
    /// Release is not composed, so such frames stay alive until then.
    fn check_frame_destruction(&self, key: FrameKey) -> Result<(), ModelError> {
        if self.frame(key)?.shadow.is_some() {
            return Err(ModelError::ShadowReleaseRequiresBackends(key));
        }
        self.check_frame_destruction_base(key)
    }
    /// [`Self::check_frame_destruction`] without the live-shadow guard: the
    /// preflight `release_shadow_frame` runs before the shadow destructor.
    pub(crate) fn check_frame_destruction_base(&self, key: FrameKey) -> Result<(), ModelError> {
        let frame = self.frame(key)?;
        if frame.emitor.as_ref().is_some_and(|emitor| {
            emitor.mesh.is_some()
                || !emitor.elements.is_empty()
                || frame.emitor_external_emission
                || self
                    .scenes
                    .iter()
                    .any(|scene| scene.tick_frames.contains(&key))
        }) {
            return Err(ModelError::EmitorCleanupUnavailable(key));
        }
        if self.state(key)?.kind == FrameKind::Sound
            && self
                .sound_frames
                .iter()
                .any(|sound| sound.key.frame() == key)
        {
            self.check_sound_destruction(self.sound_key(key)?)?;
        }
        if self.state(key)?.kind == FrameKind::Area {
            self.check_area_destruction_domain(self.area_key(key)?)?;
        }
        if self.state(key)?.kind == FrameKind::Camera {
            let camera = self.camera(self.camera_key(key)?)?;
            if !camera.constructor_complete() {
                return Err(
                    crate::frame_camera::CameraError::IncompleteConstruction(camera.key).into(),
                );
            }
        }
        if self.state(key)?.kind == FrameKind::Sector {
            self.check_sector_destruction_domain(crate::scene_ownership::SectorKey(key))?;
            self.graph.check_empty_scene_base_destruction(key)?;
            return Ok(());
        }
        if let Some(object) = self.frame(key)?.object_resources {
            let owner = self
                .loaded_visual_resources
                .as_ref()
                .ok_or(ModelError::VisualBoundsUnavailable(key))?;
            owner
                .object_mesh(object)
                .map_err(ModelError::LoadedVisual)?;
            self.graph.check_destruction_with_owned_visual(key)?;
        } else if matches!(
            self.state(key)?.kind,
            FrameKind::Mesh | FrameKind::Singlemesh
        ) && self.frame(key)?.source.is_some()
            && self.frame(key)?.source_index.is_some()
            && self.frame(key)?.visual_admission_attempted
        {
            // A parsed visual constructor survives a LoadImage interruption
            // before ObjectResources publication. Its native visual destructor
            // still runs with null resource fields and then enters frame base.
            self.graph.check_destruction_with_owned_visual(key)?;
        } else if self.state(key)?.kind == FrameKind::Mesh
            && self.frame(key)?.standalone_visual_object
        {
            // A standalone `CreateVisual(I3D_VISUAL_OBJECT)` frame owns
            // `I3D_object`'s destructor, which tolerates a null mesh and
            // chains into `~I3D_frame`.
            self.graph.check_destruction_with_owned_visual(key)?;
        } else if self.state(key)?.kind == FrameKind::Lensflare {
            let (record, _) = self.lensflare_source(key)?;
            if let Some(materials) = &self.frame(key)?.lensflare_materials {
                if materials.len() > record.glows.len()
                    || self.frame(key)?.lensflare_release_cursor > materials.len()
                {
                    return Err(ModelError::VisualBoundsUnavailable(key));
                }
                let owner = self
                    .loaded_visual_resources
                    .as_ref()
                    .ok_or(ModelError::VisualBoundsUnavailable(key))?;
                let source = self
                    .frame(key)?
                    .source
                    .as_ref()
                    .ok_or(ModelError::VisualBoundsUnavailable(key))?;
                for (glow, &material) in record
                    .glows
                    .iter()
                    .zip(materials)
                    .skip(self.frame(key)?.lensflare_release_cursor)
                {
                    if owner
                        .lensflare_material_references(source, glow.material)
                        .map(|x| x.0)
                        != Some(material)
                    {
                        return Err(ModelError::VisualBoundsUnavailable(key));
                    }
                }
            }
            self.graph.check_destruction_with_owned_visual(key)?;
        } else if let Some(projector) = &self.frame(key)?.projector {
            if let Some(texture) = projector.texture() {
                self.loaded_visual_resources
                    .as_ref()
                    .ok_or(ModelError::VisualBoundsUnavailable(key))?
                    .cpu_texture(texture)
                    .map_err(ModelError::LoadedVisual)?;
            }
            self.graph.check_destruction_with_owned_visual(key)?;
        } else {
            self.graph.check_destruction_with_owned_name(key)?;
        }
        Ok(())
    }
    pub fn model_filename(&self, model: ModelKey) -> Result<Option<ModelFileNameKey>, ModelError> {
        Ok(self.models[self.model_index(model)?].filename)
    }
    pub fn filename(&self, key: ModelFileNameKey) -> Result<&ModelFileName, ModelError> {
        if key.arena != self.lookup_owner.reference(0) {
            return Err(ModelError::ForeignArena);
        }
        self.filenames
            .get(key.slot)
            .and_then(Option::as_ref)
            .ok_or(ModelError::UnknownFilename(key))
    }
    /// Resolves a projected filename allocation identity through this arena's
    /// current owner. Slots are stable and never reused after their last Close.
    pub(crate) fn projected_filename_key(
        &self,
        slot: usize,
    ) -> Result<ModelFileNameKey, ModelError> {
        let key = ModelFileNameKey {
            arena: self.lookup_owner.reference(0),
            slot,
        };
        self.filename(key)?;
        Ok(key)
    }
    fn allocate_model_filename(&mut self, model: ModelKey, bytes: &[u8]) -> Result<(), ModelError> {
        let mi = self.model_index(model)?;
        if self.models[mi].filename.is_some() {
            return Err(ModelError::FilenameAlreadyOwned(model));
        }
        let bytes = &bytes[..bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len())];
        let mut owned = Vec::new();
        owned
            .try_reserve_exact(bytes.len())
            .map_err(|_| ModelError::AllocationOverflow)?;
        owned.extend_from_slice(bytes);
        self.filenames
            .try_reserve(1)
            .map_err(|_| ModelError::AllocationOverflow)?;
        let key = ModelFileNameKey {
            arena: self.lookup_owner.reference(0),
            slot: self.filenames.len(),
        };
        self.filenames.push(Some(ModelFileName {
            bytes: owned,
            references: 1,
        }));
        self.models[mi].filename = Some(key);
        Ok(())
    }
    /// Filename-pointer copy/retain observed at DuplicateHierarchy RVA0x33e37.
    /// The caller must already have closed the destination. This isolated step
    /// does not duplicate children or implement the whole DuplicateHierarchy.
    pub fn copy_model_filename_reference(
        &mut self,
        destination: ModelKey,
        source: ModelKey,
    ) -> Result<(), ModelError> {
        let si = self.model_index(source)?;
        let di = self.model_index(destination)?;
        if self.models[di].filename.is_some() {
            return Err(ModelError::FilenameAlreadyOwned(destination));
        }
        if let Some(key) = self.models[si].filename {
            let record = self.filenames[key.slot]
                .as_mut()
                .ok_or(ModelError::UnknownFilename(key))?;
            record.references = record
                .references
                .checked_add(1)
                .ok_or(ModelError::FilenameReferenceOverflow(key))?;
            self.models[di].filename = Some(key);
        }
        Ok(())
    }
    /// Materialize the admitted parsed frame subset into an existing shared
    /// arena. Root identity, other models, scene ownership and external frame
    /// references remain in that arena. As in LoadHierarchy603e0, all constructed
    /// frames transfer in file order before an intake error is returned.
    /// Mesh payload remains parsed backing; this does not create GPU resources.
    pub fn load_parsed_into_model(
        &mut self,
        model: ModelKey,
        source: Arc<Model>,
    ) -> Result<SharedModelContent, SharedModelLoadFailure> {
        self.load_parsed_into_model_for_root(model, source, None)
    }
    /// Explicit visual-4 intake. The suffix is retained on each live Frame;
    /// the ordinary parser path continues to reject a missing BBRD owner.
    pub fn load_parsed_billboards_into_model(
        &mut self,
        model: ModelKey,
        source: Arc<Model>,
        billboards: &[lhr_assets::BillboardSource],
    ) -> Result<SharedModelContent, SharedModelLoadFailure> {
        self.load_parsed_into_model_for_root_with_billboards(model, source, None, billboards)
    }
    pub(crate) fn load_parsed_into_model_for_root(
        &mut self,
        model: ModelKey,
        source: Arc<Model>,
        root_parent: Option<FrameKey>,
    ) -> Result<SharedModelContent, SharedModelLoadFailure> {
        self.load_parsed_into_model_for_root_with_billboards(model, source, root_parent, &[])
    }
    fn load_parsed_into_model_for_root_with_billboards(
        &mut self,
        model: ModelKey,
        source: Arc<Model>,
        root_parent: Option<FrameKey>,
        billboards: &[lhr_assets::BillboardSource],
    ) -> Result<SharedModelContent, SharedModelLoadFailure> {
        self.load_parsed_hierarchy_profile(
            model,
            source,
            root_parent,
            billboards,
            true,
            &mut |_, _| Ok(()),
        )
    }
    /// [`ModelArena::load_parsed_into_model_for_root_with_billboards`] with
    /// LoadImage's per-frame `LoadProgress` point: `frame_progress(arena, j)` runs
    /// before frame `j` is read (load4ds.cpp:128, LS3DF 0x10060eef). An
    /// `Err` is a host stop, not a load error: the loader returns at once
    /// with the frames read so far as untransferred creator references on
    /// the failure's partial content (no target pass, no root link, no
    /// AddFrame, no Release).
    pub(crate) fn load_parsed_into_model_for_root_reporting(
        &mut self,
        model: ModelKey,
        source: Arc<Model>,
        root_parent: Option<FrameKey>,
        billboards: &[lhr_assets::BillboardSource],
        frame_progress: &mut dyn FnMut(&mut ModelArena, usize) -> Result<(), ModelError>,
    ) -> Result<SharedModelContent, SharedModelLoadFailure> {
        self.load_parsed_hierarchy_profile(
            model,
            source,
            root_parent,
            billboards,
            true,
            frame_progress,
        )
    }
    fn load_parsed_hierarchy_profile(
        &mut self,
        model: ModelKey,
        source: Arc<Model>,
        root_parent: Option<FrameKey>,
        billboards: &[lhr_assets::BillboardSource],
        finalize_root: bool,
        frame_progress: &mut dyn FnMut(&mut ModelArena, usize) -> Result<(), ModelError>,
    ) -> Result<SharedModelContent, SharedModelLoadFailure> {
        let mut content = SharedModelContent {
            model,
            frames: Vec::new(),
            transferred_frames: 0,
            arena: self.lookup_owner.reference(0),
            epoch: self.lifecycle_epoch(model).unwrap_or(0),
        };
        let preflight = (|| {
            let mi = self.model_index(model)?;
            if self.models[mi].closing {
                return Err(ModelError::CloseIncomplete(model));
            }
            if !self.models[mi].frames.is_empty() {
                return Err(ModelError::ModelNotEmpty(model));
            }
            Ok(())
        })();
        if let Err(error) = preflight {
            return Err(SharedModelLoadFailure {
                error,
                partial: content,
            });
        }
        let mut morph_poses = Vec::new();
        let mut result = Ok(());
        for index in 0..source.frames.len() {
            if let Err(error) = frame_progress(self, index) {
                return Err(SharedModelLoadFailure {
                    error,
                    partial: content,
                });
            }
            let suffix = billboards
                .iter()
                .find(|record| record.frame_index == index)
                .copied();
            result = self.load_parsed_frame(
                &source,
                &mut content.frames,
                &mut morph_poses,
                index,
                suffix,
            );
            if result.is_err() {
                break;
            }
        }
        if result.is_ok() {
            for (index, frame) in source.frames.iter().enumerate() {
                if let Some(record) = &frame.target {
                    result = I3dTargetState::from_parsed_fields(
                        record.flags,
                        &record.frame_indices,
                        &content.frames,
                    )
                    .map_err(ModelError::Target)
                    .and_then(|state| {
                        self.graph
                            .apply_target_load_image_state(content.frames[index], state)
                            .map_err(ModelError::from)
                    });
                    if result.is_err() {
                        break;
                    }
                }
            }
        }
        if let Err(error) = self.transfer_shared_model_content_for_root(&mut content, root_parent) {
            return Err(SharedModelLoadFailure {
                error,
                partial: content,
            });
        }
        if result.is_ok() && root_parent.is_none() && finalize_root {
            result = self.mark_loaded_model_root(model.root());
        }
        match result {
            Ok(()) => Ok(content),
            Err(error) => Err(SharedModelLoadFailure {
                error,
                partial: content,
            }),
        }
    }
    /// Resume only the pending ownership transfers of a failed host intake.
    /// The source mapping must belong to this arena and retain its creator
    /// references; successfully transferred entries are never released twice.
    pub fn transfer_shared_model_content(
        &mut self,
        content: &mut SharedModelContent,
    ) -> Result<(), ModelError> {
        self.transfer_shared_model_content_for_root(content, None)
    }
    fn transfer_shared_model_content_for_root(
        &mut self,
        content: &mut SharedModelContent,
        root_parent: Option<FrameKey>,
    ) -> Result<(), ModelError> {
        if content.arena != self.lookup_owner.reference(0) {
            return Err(ModelError::ForeignArena);
        }
        if content.epoch != self.lifecycle_epoch(content.model)? {
            return Err(ModelError::StaleParsedContent(content.model));
        }
        while content.transferred_frames < content.frames.len() {
            let key = content.frames[content.transferred_frames];
            if self.graph.links(key)?.parent.is_none() {
                self.link_frame(key, Some(root_parent.unwrap_or(content.model.root())), 0)?;
            }
            self.add_frame(content.model, key)?;
            self.release(key)?;
            content.transferred_frames += 1;
        }
        Ok(())
    }
    /// Actual Installation read and static-scene parser connected to the shared
    /// arena. Close precedes lookup, and failed replacement retains the parsed
    /// loaded prefix. A successful load owns a fresh filename descriptor.
    /// This is a host path API, not original Open335a0: it accepts .4ds directly,
    /// has no loader callbacks or animation path.
    /// The parser itself rejects malformed bytes before frame construction.
    pub fn reopen_model_asset(
        &mut self,
        model: ModelKey,
        installation: &lhr_assets::Installation,
        path: &str,
    ) -> Result<SharedModelContent, SharedModelLoadFailure> {
        let identity = self.lookup_owner.reference(0);
        let epoch = self.lifecycle_epoch(model).unwrap_or(0);
        let empty = || SharedModelContent {
            model,
            frames: Vec::new(),
            transferred_frames: 0,
            arena: identity,
            epoch,
        };
        self.close(model).map_err(|error| SharedModelLoadFailure {
            error,
            partial: empty(),
        })?;
        let bytes = installation
            .read(path)
            .map_err(|error| SharedModelLoadFailure {
                error: ModelError::Asset(error.to_string()),
                partial: empty(),
            })?;
        let parsed = if self.permissive_original_data() {
            lhr_assets::parse_four_ds_scene_billboards_permissive(&bytes)
        } else {
            lhr_assets::parse_four_ds_scene_morphs(&bytes)
        }
        .map_err(|error| SharedModelLoadFailure {
            error: ModelError::Asset(error.to_string()),
            partial: empty(),
        })?;
        let content = self.load_parsed_billboards_into_model(
            model,
            Arc::new(parsed.model),
            &parsed.billboards,
        )?;
        if let Err(error) = self.allocate_model_filename(model, path.as_bytes()) {
            return Err(SharedModelLoadFailure {
                error,
                partial: content,
            });
        }
        if let Err(error) = self.propagate_model_name(model) {
            return Err(SharedModelLoadFailure {
                error,
                partial: content,
            });
        }
        Ok(content)
    }
    /// Static zero-flag/no-callback Open composition: close first, follow the
    /// original LoadHierarchy filename rewrite, restore fast-find after loading,
    /// create a fresh filename descriptor, then propagate a named model prefix.
    /// Geometry/texture ownership is the concrete CPU adapter, not native
    /// LoadImage allocation or GPU upload. Malformed source files, animations,
    /// unsupported visuals and backend failures remain host availability errors;
    /// their native loader failure prefixes/diagnostics are not emulated.
    pub fn open_original_static_model(
        &mut self,
        model: ModelKey,
        installation: &lhr_assets::Installation,
        input_name: &str,
    ) -> Result<SharedModelContent, SharedModelLoadFailure> {
        self.open_original_static_profile(model, installation, input_name, false, false)
    }
    /// Original cache caller profile: flags0x10 with non-null410c50 thunk and
    /// null outer callback. Static geometry admits no animation set, and the
    /// original progress-event8 calls are disabled because flag2 is clear.
    /// This CPU resource adapter does not claim native LoadImage allocation.
    pub fn open_original_static_cache_model(
        &mut self,
        model: ModelKey,
        installation: &lhr_assets::Installation,
        input_name: &str,
    ) -> Result<SharedModelContent, SharedModelLoadFailure> {
        self.open_original_static_profile(model, installation, input_name, true, false)
    }
    /// Original cache caller with the general hierarchy companion path. A
    /// nonzero LoadAnimCount executes one actual 5DS resource Open/binding after
    /// geometry/resource transfer, before EndLoad/Update and filename ownership.
    /// Static-only APIs retain their explicit animation admission boundary.
    pub fn open_original_cache_model(
        &mut self,
        model: ModelKey,
        installation: &lhr_assets::Installation,
        input_name: &str,
    ) -> Result<SharedModelContent, SharedModelLoadFailure> {
        self.open_original_static_profile(model, installation, input_name, true, true)
    }
    pub fn static_model_load_profile(&self) -> Option<StaticModelLoadProfile> {
        self.static_load_profile
    }
    fn open_original_static_profile(
        &mut self,
        model: ModelKey,
        installation: &lhr_assets::Installation,
        input_name: &str,
        cache_thunk: bool,
        companion: bool,
    ) -> Result<SharedModelContent, SharedModelLoadFailure> {
        let arena = self.lookup_owner.reference(0);
        let empty = || SharedModelContent {
            model,
            frames: vec![],
            transferred_frames: 0,
            arena,
            epoch: 0,
        };
        self.close(model).map_err(|error| SharedModelLoadFailure {
            error,
            partial: empty(),
        })?;
        self.static_load_profile = Some(if cache_thunk {
            StaticModelLoadProfile::CacheThunkNoOuter
        } else {
            StaticModelLoadProfile::NoCallback
        });
        let filename = input_name.as_bytes();
        let filename = &filename[..filename
            .iter()
            .position(|&byte| byte == 0)
            .unwrap_or(filename.len())];
        let path =
            original_static_geometry_path(filename).map_err(|error| SharedModelLoadFailure {
                error,
                partial: empty(),
            })?;
        let fast_find = self.fast_tree.enabled;
        let named = !self
            .frame(model.root())
            .map_err(|error| SharedModelLoadFailure {
                error,
                partial: empty(),
            })?
            .name_bytes
            .is_empty();
        if named {
            self.fast_tree.enabled = false;
        }
        let loaded = (|| {
            let bytes =
                installation
                    .read_original_path(&path)
                    .map_err(|error| SharedModelLoadFailure {
                        error: ModelError::Asset(error.to_string()),
                        partial: empty(),
                    })?;
            let source = if companion {
                if self.permissive_original_data() {
                    lhr_assets::parse_four_ds_hierarchy_permissive(&bytes)
                } else {
                    lhr_assets::parse_four_ds_hierarchy(&bytes)
                }
            } else {
                let parsed = if self.permissive_original_data() {
                    lhr_assets::parse_four_ds_scene_billboards_permissive(&bytes)
                } else {
                    lhr_assets::parse_four_ds_scene_morphs(&bytes)
                };
                parsed.map(|source| lhr_assets::HierarchyModel {
                    model: source.model,
                    billboards: source.billboards,
                    load_animation_count: 0,
                })
            }
            .map_err(|error| SharedModelLoadFailure {
                error: ModelError::Asset(error.to_string()),
                partial: empty(),
            })?;
            let content = self.load_parsed_hierarchy_profile(
                model,
                Arc::new(source.model),
                None,
                &source.billboards,
                !companion,
                &mut |_, _| Ok(()),
            )?;
            if let Err(error) = self.load_plain_visual_resources(model, installation) {
                return Err(SharedModelLoadFailure {
                    error,
                    partial: content,
                });
            }
            if companion {
                let animation = if source.load_animation_count != 0 {
                    // LoadHierarchy603e0 uses nonzero as one companion request,
                    // not a loop count. Open60840 applies the same suffix rewrite.
                    let animation_path = format!("{}.5ds", &path[..path.len() - 4]);
                    (|| {
                        let bytes = installation
                            .read_original_path(&animation_path)
                            .map_err(|error| ModelError::Asset(error.to_string()))?;
                        let source = lhr_assets::animation::parse_5ds(&bytes)
                            .map_err(|error| ModelError::Asset(error.to_string()))?;
                        let resource = crate::animation_controller::LiveAnimationResource::new(
                            Arc::new(source),
                            2,
                        )
                        .ok_or(ModelError::AllocationOverflow)?;
                        // Native writes default mode2, invokes SetAnimation,
                        // ignores its HRESULT, then releases its temporary owner.
                        self.bind_loaded_model_animation(model, Some(&resource))?;
                        Ok::<(), ModelError>(())
                    })()
                } else {
                    Ok(())
                };
                // Native finalization follows companion Release even when its
                // Open failed. Retain that reached root prefix on host failure.
                if let Err(error) = self.mark_loaded_model_root(model.root()) {
                    return Err(SharedModelLoadFailure {
                        error,
                        partial: content,
                    });
                }
                if let Err(error) = animation {
                    return Err(SharedModelLoadFailure {
                        error,
                        partial: content,
                    });
                }
            }
            Ok(content)
        })();
        self.fast_tree.enabled = fast_find;
        let content = loaded?;
        if let Err(error) = self.allocate_model_filename(model, filename) {
            return Err(SharedModelLoadFailure {
                error,
                partial: content,
            });
        }
        if named {
            if let Err(error) = self.propagate_model_name(model) {
                return Err(SharedModelLoadFailure {
                    error,
                    partial: content,
                });
            }
        }
        Ok(content)
    }
    pub(crate) fn frame_index(&self, key: FrameKey) -> Result<usize, ModelError> {
        let i = key.0.checked_sub(1).ok_or(ModelError::UnknownFrame(key))? as usize;
        self.frames
            .get(i)
            .filter(|f| f.key == key && f.alive)
            .map(|_| i)
            .ok_or(ModelError::UnknownFrame(key))
    }
    pub(crate) fn model_index(&self, key: ModelKey) -> Result<usize, ModelError> {
        self.frame_index(key.root())
            .map_err(|_| ModelError::UnknownModel(key))?;
        self.models
            .iter()
            .position(|m| m.key == key)
            .ok_or(ModelError::UnknownModel(key))
    }
    pub fn frame(&self, key: FrameKey) -> Result<&LoadedFrame, ModelError> {
        Ok(&self.frames[self.frame_index(key)?])
    }
    pub fn user_data(
        &self,
        key: FrameKey,
    ) -> Result<crate::actor_frames::FrameUserData, ModelError> {
        Ok(self.frame(key)?.user_data)
    }
    /// Import the caller-owned userdata record projection. This neither writes
    /// through the native pointer nor creates/retains the actor it refers to.
    pub fn set_user_data(
        &mut self,
        key: FrameKey,
        data: crate::actor_frames::FrameUserData,
    ) -> Result<(), ModelError> {
        let index = self.frame_index(key)?;
        self.frames[index].user_data = match data {
            crate::actor_frames::FrameUserData::ExternalRecord(0) => {
                crate::actor_frames::FrameUserData::Null
            }
            value => value,
        };
        Ok(())
    }
    pub fn set_actor_data(
        &mut self,
        key: FrameKey,
        data: crate::actor_world::FrameActorData,
    ) -> Result<(), ModelError> {
        self.frame_index(key)?;
        let data = match data {
            crate::actor_world::FrameActorData::Null => crate::actor_frames::FrameUserData::Null,
            crate::actor_world::FrameActorData::Present(actor) => {
                crate::actor_frames::FrameUserData::ActorRecord(
                    self.create_actor_data_record(actor)?,
                )
            }
        };
        self.set_user_data(key, data)
    }
    /// Import only the first actor word of an externally supplied record. The
    /// record belongs to this owner independently of every frame pointer to it.
    pub fn create_actor_data_record(
        &mut self,
        actor: Option<crate::script_scheduler::ActorReferenceId>,
    ) -> Result<crate::actor_frames::ActorDataRecordId, ModelError> {
        let raw = u32::try_from(self.actor_data_records.len())
            .ok()
            .and_then(|index| index.checked_add(1))
            .ok_or(ModelError::AllocationOverflow)?;
        self.actor_data_records
            .try_reserve(1)
            .map_err(|_| ModelError::AllocationOverflow)?;
        let identity = crate::actor_frames::ActorDataRecordId(self.lookup_reference(FrameKey(raw)));
        let offset = NEXT_ACTOR_RECORD_VEHICLE_OFFSET
            .try_update(
                std::sync::atomic::Ordering::Relaxed,
                std::sync::atomic::Ordering::Relaxed,
                |offset| offset.checked_add(16).filter(|next| *next <= 0x0100_0000),
            )
            .map_err(|_| ModelError::AllocationOverflow)?;
        let vehicle_token = 0xff00_0000u32
            .checked_add(offset)
            .ok_or(ModelError::AllocationOverflow)?;
        self.actor_data_records
            .push(crate::actor_frames::ActorDataRecord {
                identity,
                actor,
                alive: true,
                vehicle_token,
            });
        Ok(identity)
    }
    fn actor_data_record_index(
        &self,
        record: crate::actor_frames::ActorDataRecordId,
    ) -> Result<usize, ModelError> {
        let index = record
            .0
            .identity()
            .checked_sub(1)
            .ok_or(ModelError::UnknownActorDataRecord(record))? as usize;
        self.actor_data_records
            .get(index)
            .filter(|entry| entry.alive && entry.identity == record)
            .map(|_| index)
            .ok_or(ModelError::UnknownActorDataRecord(record))
    }
    pub fn actor_data_record(
        &self,
        record: crate::actor_frames::ActorDataRecordId,
    ) -> Result<Option<crate::script_scheduler::ActorReferenceId>, ModelError> {
        Ok(self.actor_data_records[self.actor_data_record_index(record)?].actor)
    }
    pub(crate) fn actor_data_record_vehicle_token(
        &self,
        record: crate::actor_frames::ActorDataRecordId,
    ) -> Result<u32, ModelError> {
        Ok(self.actor_data_records[self.actor_data_record_index(record)?].vehicle_token)
    }
    pub(crate) fn actor_data_record_for_vehicle_token(
        &self,
        token: u32,
    ) -> Result<crate::actor_frames::ActorDataRecordId, ModelError> {
        let record = self
            .actor_data_records
            .iter()
            .find(|record| record.vehicle_token == token)
            .ok_or(ModelError::AllocationOverflow)?
            .identity;
        self.actor_data_record_index(record)?; // Full Arena scope/generation and liveness.
        Ok(record)
    }
    pub fn live_actor_data_record_count(&self) -> usize {
        self.actor_data_records
            .iter()
            .filter(|record| record.alive)
            .count()
    }
    /// Explicit host retirement only after the Scene has no surviving frames.
    /// The caller additionally proves its actual actor context is dead. Tokens
    /// and retained diagnostic record slots are never reused.
    pub(crate) fn retire_actor_data_records_host_after_frames(&mut self) -> Result<(), ModelError> {
        if self.live_frame_count() != 0 {
            return Err(ModelError::AllocationOverflow);
        }
        for record in &mut self.actor_data_records {
            record.alive = false;
        }
        Ok(())
    }
    pub fn set_actor_data_record(
        &mut self,
        record: crate::actor_frames::ActorDataRecordId,
        actor: Option<crate::script_scheduler::ActorReferenceId>,
    ) -> Result<(), ModelError> {
        let index = self.actor_data_record_index(record)?;
        self.actor_data_records[index].actor = actor;
        Ok(())
    }
    /// Explicit host lifetime end of the external record. This is not a native
    /// record destructor. Any surviving frame pointer then fails closed on read.
    pub fn retire_actor_data_record(
        &mut self,
        record: crate::actor_frames::ActorDataRecordId,
    ) -> Result<(), ModelError> {
        let index = self.actor_data_record_index(record)?;
        self.actor_data_records[index].alive = false;
        Ok(())
    }
    pub(crate) fn set_frame_on(&mut self, key: FrameKey, on: u32) -> Result<(), ModelError> {
        self.frame_index(key)?;
        // Scene's virtual SetOn slot is the empty PC RVA 0x5240 override.
        // Sector and the other admitted kinds retain base SetOn semantics.
        if self.graph.state(key)?.kind != FrameKind::Scene {
            self.graph.set_on(key, on)?;
        }
        Ok(())
    }
    pub fn model(&self, key: ModelKey) -> Result<&LoadedModel, ModelError> {
        Ok(&self.models[self.model_index(key)?])
    }
    pub fn state(&self, key: FrameKey) -> Result<&I3dFrameState, ModelError> {
        self.frame_index(key)?;
        Ok(self.graph.state(key)?)
    }
    /// Refreshed 4x4 row-major local matrix (`I3D_frame::GetLocalMatrix`, GAME `0x40de20`).
    pub fn frame_local_matrix(&mut self, key: FrameKey) -> Result<[[f32; 4]; 4], ModelError> {
        self.frame_index(key)?;
        let e = self.graph.local_matrix(key)?.elements;
        Ok([
            [e[0], e[1], e[2], e[3]],
            [e[4], e[5], e[6], e[7]],
            [e[8], e[9], e[10], e[11]],
            [e[12], e[13], e[14], e[15]],
        ])
    }
    #[cfg(test)]
    pub(crate) fn add_model_member_for_test(&mut self, model: ModelKey, member: FrameKey) {
        let mi = self.model_index(model).expect("live model");
        self.models[mi].frames.push(member);
    }
    pub fn links(&self, key: FrameKey) -> Result<crate::frame_transform::FrameLinks, ModelError> {
        self.frame_index(key)?;
        Ok(self.graph.links(key)?)
    }
    /// Safe script `FRM_LINKTO` reparenting (`I3D_frame::LinkTo` with
    /// `I3DLINK_UPDMATRIX`): guards against self/ancestor cycles before linking,
    /// falls back to plain `link_to` if `I3DLINK_UPDMATRIX` hits a degenerate
    /// matrix, and updates the frame transform. Returns `Ok(true)` when linked
    /// and `Ok(false)` when skipped by the cycle guard.
    pub fn link_frame_to_safe(
        &mut self,
        child: FrameKey,
        parent: Option<FrameKey>,
    ) -> Result<bool, ModelError> {
        self.frame_index(child)?;
        if let Some(mut ancestor) = parent {
            self.frame_index(ancestor)?;
            let mut reached_root = false;
            for _ in 0..4096 {
                if ancestor == child {
                    return Ok(false);
                }
                match self.graph.links(ancestor)?.parent {
                    Some(next) => ancestor = next,
                    None => {
                        reached_root = true;
                        break;
                    }
                }
            }
            if !reached_root {
                return Ok(false);
            }
        }
        match self.link_frame(child, parent, crate::frame_transform::I3DLINK_UPDMATRIX) {
            Ok(_) => {}
            Err(ModelError::Frame(
                FrameError::NumericDomain(_)
                | FrameError::QuaternionFromMatrixUnavailable
                | FrameError::DirectionFromVectorsUnavailable,
            )) => {
                if self.link_frame(child, parent, 0).is_err() {
                    return Ok(false);
                }
            }
            Err(_) => return Ok(false),
        }
        let _ = self.update_frame(child);
        Ok(true)
    }
    /// `I3D_frame::GetChild(index)` over the live hierarchy links (the
    /// frame graph's `child_at` projection); `None` is the NULL return.
    pub fn child_at(&self, parent: FrameKey, index: i32) -> Result<Option<FrameKey>, ModelError> {
        self.frame_index(parent)?;
        Ok(self.graph.child_at(parent, index)?)
    }
    /// Primary sector frame of a scene for the light-cache collector
    /// (`C_game::UseLightCacheSystem` walks the primary sector's subtree,
    /// mafia-re game/mission/game.cpp:5923 at pin fe7e746). `None` is
    /// unavailable storage (unknown scene or no linked sector), not an
    /// empty sector.
    pub fn primary_sector_frame(
        &self,
        scene: crate::scene_ownership::SceneKey,
    ) -> Option<FrameKey> {
        let owner = self.scenes.iter().find(|s| s.key == scene)?;
        Some(owner.sector_head?.frame())
    }
    pub fn joint_state(&self, key: FrameKey) -> Result<&I3dJointState, ModelError> {
        self.frame_index(key)?;
        Ok(self.graph.joint_state(key)?)
    }
    /// Rebuild the retained first-LOD pose only when an owned Joint update has
    /// invalidated a Singlemesh bound. The source Arc and source-index mapping
    /// are required; an incomplete model cannot invent a definition or joints.
    pub(crate) fn refresh_owned_singlemesh_pose(
        &mut self,
        key: FrameKey,
    ) -> Result<(), ModelError> {
        let frame = self.frame(key)?;
        if self.state(key)?.kind != FrameKind::Singlemesh || frame.object_resources.is_none() {
            return Err(ModelError::VisualBoundsUnavailable(key));
        }
        let model = match frame.owner {
            Some(crate::scene_ownership::FrameOwner::Model(model)) => model,
            _ => return Err(ModelError::VisualBoundsUnavailable(key)),
        };
        let source = frame
            .source
            .as_ref()
            .cloned()
            .ok_or(ModelError::VisualBoundsUnavailable(key))?;
        let mi = self.model_index(model)?;
        if self.models[mi].closing || self.models[mi].skin_pose.is_none() {
            return Err(ModelError::SkinPose(SkinPoseError::Source(
                "owned singlemesh pose unavailable",
            )));
        }
        if let Some(error) = self.models[mi].skin_pose_error.clone() {
            return Err(ModelError::SkinPose(error));
        }
        if self.state(key)?.visual_flags & 0x20000 != 0 {
            return Ok(());
        }
        let mut ordered = vec![None; source.frames.len()];
        for &member in &self.models[mi].frames {
            let frame = self.frame(member)?;
            let Some(index) = frame.source_index else {
                return Err(ModelError::SkinPose(SkinPoseError::Source(
                    "singlemesh source mapping",
                )));
            };
            if index >= ordered.len()
                || !frame
                    .source
                    .as_ref()
                    .is_some_and(|s| Arc::ptr_eq(s, &source))
                || ordered[index].replace(member).is_some()
            {
                return Err(ModelError::SkinPose(SkinPoseError::Source(
                    "singlemesh source mapping",
                )));
            }
        }
        let ordered =
            ordered
                .into_iter()
                .collect::<Option<Vec<_>>>()
                .ok_or(ModelError::SkinPose(SkinPoseError::Source(
                    "singlemesh source mapping",
                )))?;
        let pose = match SinglemeshPose::build(
            &source,
            &ordered,
            &mut self.graph,
            &mut self.models[mi].morph_poses,
        ) {
            Ok(pose) => pose,
            Err(error) => {
                self.models[mi].skin_pose_error = Some(error.clone());
                return Err(ModelError::SkinPose(error));
            }
        };
        self.models[mi].skin_pose = Some(pose);
        Ok(())
    }
    /// Host render-admission guard after a Tick wrote a pose but could not
    /// finish its model update. Keep the owned pose and any earlier failure;
    /// an old vertex result must not stand in for the interrupted operation.
    pub(crate) fn interrupt_owned_model_animation_pose(
        &mut self,
        model: ModelKey,
    ) -> Result<(), ModelError> {
        let mi = self.model_index(model)?;
        if self.models[mi].skin_pose.is_some() && self.models[mi].skin_pose_error.is_none() {
            self.models[mi].skin_pose_error = Some(SkinPoseError::Source(
                "model animation pose update interrupted",
            ));
        }
        Ok(())
    }
    /// Prepare the selected LOD only after the live render selector admits it.
    /// Its skin definition and source vertices belong to the original source
    /// Arc; a failed derived evaluation poisons this model's pose admission.
    pub(crate) fn prepare_owned_selected_singlemesh_lod(
        &mut self,
        key: FrameKey,
        lod_index: u32,
    ) -> Result<(), ModelError> {
        self.refresh_owned_singlemesh_pose(key)?;
        if lod_index == 0 {
            return Ok(());
        }
        let frame = self.frame(key)?;
        let model = match frame.owner {
            Some(crate::scene_ownership::FrameOwner::Model(model)) => model,
            _ => return Err(ModelError::VisualBoundsUnavailable(key)),
        };
        let source = frame
            .source
            .as_ref()
            .cloned()
            .ok_or(ModelError::VisualBoundsUnavailable(key))?;
        let index = frame
            .source_index
            .ok_or(ModelError::VisualBoundsUnavailable(key))?;
        let mi = self.model_index(model)?;
        if let Some(error) = self.models[mi].skin_pose_error.clone() {
            return Err(ModelError::SkinPose(error));
        }
        let pose = self.models[mi]
            .skin_pose
            .as_mut()
            .ok_or(ModelError::SkinPose(SkinPoseError::Source(
                "owned singlemesh pose unavailable",
            )))?;
        if let Err(error) =
            pose.prepare_selected_lod(&source, index, lod_index as usize, key, &mut self.graph)
        {
            self.models[mi].skin_pose_error = Some(error.clone());
            return Err(ModelError::SkinPose(error));
        }
        Ok(())
    }

    /// Borrow the committed CPU result for the exact live selected LOD.
    /// Geometry, UVs and material groups remain owned by ObjectResources;
    /// this supplies only evaluated position and normal pairs.
    pub(crate) fn owned_singlemesh_selected_vertices(
        &self,
        key: FrameKey,
        lod_index: u32,
    ) -> Result<&[crate::singlemesh_deformation::SkinVertex], ModelError> {
        let frame = self.frame(key)?;
        if self.state(key)?.kind != FrameKind::Singlemesh || frame.object_resources.is_none() {
            return Err(ModelError::VisualBoundsUnavailable(key));
        }
        let model = match frame.owner {
            Some(crate::scene_ownership::FrameOwner::Model(model)) => model,
            _ => return Err(ModelError::VisualBoundsUnavailable(key)),
        };
        let mi = self.model_index(model)?;
        if let Some(error) = &self.models[mi].skin_pose_error {
            return Err(ModelError::SkinPose(error.clone()));
        }
        if self.state(key)?.visual_flags & 0x20000 == 0 {
            return Err(ModelError::Frame(FrameError::SinglemeshBoundsUnavailable(
                key,
            )));
        }
        let index = frame
            .source_index
            .ok_or(ModelError::VisualBoundsUnavailable(key))?;
        self.models[mi]
            .skin_pose
            .as_ref()
            .and_then(|p| p.selected_vertices(index, lod_index as usize))
            .ok_or(ModelError::SkinPose(SkinPoseError::Source(
                "owned selected singlemesh vertices unavailable",
            )))
    }

    /// Retained first-LOD inspection spelling used by existing source probes.
    #[cfg(test)]
    pub(crate) fn owned_singlemesh_lod0_vertices(
        &self,
        key: FrameKey,
        lod_index: u32,
    ) -> Result<&[crate::singlemesh_deformation::SkinVertex], ModelError> {
        if lod_index != 0 {
            return Err(ModelError::SkinPose(SkinPoseError::Source(
                "first-LOD inspection requires LOD0",
            )));
        }
        self.owned_singlemesh_selected_vertices(key, lod_index)
    }
    pub fn singlemesh_bound_volume(
        &self,
        key: FrameKey,
    ) -> Result<crate::singlemesh_bounds::SinglemeshBoundVolume, ModelError> {
        self.frame_index(key)?;
        Ok(self.graph.singlemesh_bound_volume(key)?)
    }
    pub fn retain(&mut self, key: FrameKey) -> Result<(), ModelError> {
        let i = self.frame_index(key)?;
        self.frames[i].references = self.frames[i]
            .references
            .checked_add(1)
            .filter(|&count| count <= i32::MAX as u32)
            .ok_or(ModelError::ReferenceOverflow(key))?;
        Ok(())
    }
    /// Common base tail after a separately executed, admitted scene/sector
    /// destructor. General Release deliberately retains its derived guard.
    pub(crate) fn destroy_empty_scene_base(&mut self, key: FrameKey) -> Result<(), ModelError> {
        let index = self.frame_index(key)?;
        if self.frames[index].owner.is_some()
            || self.frames[index].object_resources.is_some()
            || self.frames[index].projector.is_some()
        {
            return Err(crate::frame_transform::FrameError::UnsupportedDestruction(key).into());
        }
        self.graph.check_empty_scene_base_destruction(key)?;
        self.remove_frame_name_registration(key)?;
        self.graph.destroy_base(key)?;
        let frame = &mut self.frames[index];
        frame.references = 0;
        frame.alive = false;
        frame.properties = Vec::new();
        frame.name_bytes = Vec::new();
        frame.original_name_bytes = None;
        frame.source = None;
        frame.user_data = crate::actor_frames::FrameUserData::Null;
        self.callbacks.remove_slot(key);
        self.last_destroyed_frame = Some(key);
        Ok(())
    }
    /// Release the owned reference. Unsupported derived effects are rejected
    /// before decrementing the last reference; completed earlier Close releases
    /// remain observable. Dead stable keys never identify a later allocation.
    pub fn release(&mut self, key: FrameKey) -> Result<(), ModelError> {
        self.check_scene_frame_available(key)?;
        self.release_inner(key)
    }
    /// LS3DF.dll SHA-256 e211c85009440d6c032f2074d79184f074a9a046574648745c2594b4cef178a6,
    /// RVA 0x1ab00. Upstream working name I3D_frame::DeleteFromOwner
    /// (mafia-re I3d_frame.cpp:108-123), not an evidenced original symbol.
    /// Ghidra body FUN_1001ab00 (79B/34 insn/9BB, dbgPrintf callee, invalid-
    /// owner-type string) -> tier differential. Order-exact: owner-membership
    /// removal only (MODEL/SCENE owners); hierarchy unlink and cache work
    /// stay with release_inner. Unknown/absent owner kinds are explicit
    /// errors (native dbgPrintf path); ownerless frames are a clean no-op.
    pub fn detach_from_owner(&mut self, key: FrameKey) -> Result<(), ModelError> {
        let i = self.frame_index(key)?;
        let (owner, position) = match self.frames[i].owner {
            None => return Ok(()),
            Some(owner) => {
                self.check_owner_available(owner)?;
                let position = self
                    .owner_frames(owner)?
                    .iter()
                    .position(|&k| k == key)
                    .ok_or(ModelError::UnknownFrame(key))?;
                (owner, position)
            }
        };
        // MODEL and SCENE owners remove membership; any other owner byte is
        // rejected without mutating (native default/dbgPrintf branch). The
        // host enum cannot spell unknown bytes, so the guard stays explicit.
        if !matches!(
            owner,
            crate::scene_ownership::FrameOwner::Model(_)
                | crate::scene_ownership::FrameOwner::Scene(_)
        ) {
            return Err(ModelError::UnknownFrame(key));
        }
        self.owner_frames_mut(owner)?.swap_remove(position);
        self.frames[i].owner = None;
        Ok(())
    }
    /// LS3DF.dll SHA-256 e211c85009440d6c032f2074d79184f074a9a046574648745c2594b4cef178a6,
    /// RVA 0x1c5b0. Upstream working name I3D_frame::Duplicate
    /// (mafia-re I3d_frame.cpp:799-830), not an evidenced original symbol.
    /// Ghidra body FUN_1001c5b0 (334B/104 insn/13BB, RemoveFromFFTree/
    /// AddToFFTree/dbgPrintf/ErrorHandler callees, OOM string) -> tier
    /// differential. Order-exact: null source maps to UnknownFrame (host
    /// projection of the 0x80000007 word); FFTree removal; common words via
    /// duplicate_common_fields (local/scale/rotation, masked flags + UPDATE,
    /// update_count+1); callback slot copy (no flag touch); property copy
    /// with ignored status; name allocation with OOM failure prefix
    /// (preceding stores retained, AllocationOverflow for the 0x80000002
    /// word path — host-defensive, test-sized names cannot force it);
    /// strcpy; orig-offset preserve; fast-find re-registration.
    pub fn duplicate_frame(&mut self, dst: FrameKey, src: FrameKey) -> Result<(), ModelError> {
        self.frame(src).map_err(|_| ModelError::UnknownFrame(src))?;
        self.frame(dst).map_err(|_| ModelError::UnknownFrame(dst))?;
        self.remove_frame_name_registration(dst)?;
        // Orig offset comes from the admitted name-pointer word (host
        // original_name_bytes is a separate Vec, so native interior-pointer
        // arithmetic has no host equivalent).
        let (src_name, src_orig_offset) = {
            let s = self.frame(src)?;
            let off = match s.name_pointer {
                crate::frame_fast_lookup::OriginalFrameName::Offset(off) => Some(off),
                _ => None,
            };
            (s.name_bytes.clone(), off)
        };
        self.graph
            .duplicate_common_fields(dst, src)
            .map_err(ModelError::Frame)?;
        // Callback word copy through the arena registry (no flag touch).
        self.callbacks.copy_slot(dst, src);
        // Property copy; the native status is ignored like the original.
        let src_prop = self.frames[self.frame_index(src)?].properties.clone();
        let _ = self.set_frame_property(dst, Some(&src_prop));
        if src_name.is_empty() {
            let di = self.frame_index(dst)?;
            let d = &mut self.frames[di];
            d.name_bytes = Vec::new();
            d.original_name_bytes = None;
            // Null names skip fast-find registration (insertion_name rejects
            // null; native AddToFFTree dereferences stored names).
            d.name_is_null = true;
            d.name_pointer = crate::frame_fast_lookup::OriginalFrameName::Null;
        } else {
            let mut owned = Vec::new();
            owned
                .try_reserve(src_name.len() + 1)
                .map_err(|_| ModelError::AllocationOverflow)?;
            owned.extend_from_slice(&src_name);
            let generation = self.fresh_name_generation(owned.len())?;
            let di = self.frame_index(dst)?;
            let d = &mut self.frames[di];
            d.name_bytes = owned;
            d.original_name_bytes = Some(match src_orig_offset {
                // Admitted offsets stay in range (verbatim name copy);
                // out-of-range falls back to the full name (host admission).
                Some(off) if off <= d.name_bytes.len() => d.name_bytes[off..].to_vec(),
                _ => d.name_bytes.clone(),
            });
            // Admit the duplicated name for registration (generation is fresh;
            // offset mirrors the source pointer word).
            d.name_is_null = false;
            d.name_generation = generation;
            d.name_pointer = match src_orig_offset {
                Some(off) => crate::frame_fast_lookup::OriginalFrameName::Offset(off),
                None => crate::frame_fast_lookup::OriginalFrameName::Offset(0),
            };
            self.register_frame_name(dst)?;
        }
        Ok(())
    }
    /// Original joint Duplicate derived half, PC RVA 0x1eeb0 (contract:
    /// entry/mid/byte probes incl. CMP [EAX+0x110],0x0a, no Ghidra body;
    /// mafia-re I3d_joint.cpp:56-69). Upstream working name, not an evidenced
    /// original symbol. Order-exact: null limb (UnknownFrame analogue) ->
    /// type-gated bone/flags/index stores (JOINTF_LOADED mask, I3D.h:2033)
    /// -> common duplicate_frame tail.
    pub fn duplicate_joint_derived(
        &mut self,
        dst: FrameKey,
        src: FrameKey,
    ) -> Result<(), ModelError> {
        self.frame(src).map_err(|_| ModelError::UnknownFrame(src))?;
        self.frame(dst).map_err(|_| ModelError::UnknownFrame(dst))?;
        if self.state(src)?.kind == FrameKind::Joint && self.state(dst)?.kind == FrameKind::Joint {
            let source = *self.graph.joint_state(src)?;
            self.graph.joint_state_mut(dst)?.bone_matrix = source.bone_matrix;
            self.graph.joint_state_mut(dst)?.flags =
                source.flags & crate::joint_state::JOINTF_LOADED;
            self.graph.joint_state_mut(dst)?.index = source.index;
        }
        self.duplicate_frame(dst, src)
    }
    pub(crate) fn release_inner(&mut self, key: FrameKey) -> Result<(), ModelError> {
        self.release_inner_after_derived(key, false)
    }
    /// The Release body; `shadow_derived_done` marks a shadow carrier whose
    /// derived destructor [`ModelArena::release_shadow_frame`] already ran,
    /// so only the base frame tail remains (it is not a model to close).
    /// The owner membership the base destructor removes, checked before any
    /// Release effect.
    pub(crate) fn release_owner_position(
        &self,
        key: FrameKey,
    ) -> Result<Option<(crate::scene_ownership::FrameOwner, usize)>, ModelError> {
        let Some(owner) = self.frame(key)?.owner else {
            return Ok(None);
        };
        self.check_owner_available(owner)?;
        let position = self
            .owner_frames(owner)?
            .iter()
            .position(|&k| k == key)
            .ok_or_else(|| match owner {
                crate::scene_ownership::FrameOwner::Model(model) => {
                    ModelError::FrameNotOwned { model, frame: key }
                }
                crate::scene_ownership::FrameOwner::Scene(scene) => {
                    crate::scene_ownership::SceneOwnerError::FrameNotOwned { scene, frame: key }
                        .into()
                }
            })?;
        Ok(Some((owner, position)))
    }
    pub(crate) fn release_inner_after_derived(
        &mut self,
        key: FrameKey,
        shadow_derived_done: bool,
    ) -> Result<(), ModelError> {
        let i = self.frame_index(key)?;
        if self.frames[i].references > 1 {
            self.frames[i].references -= 1;
            return Ok(());
        }
        self.check_frame_destruction(key)?;
        let owner_position = self.release_owner_position(key)?;
        if self.graph.state(key)?.kind == FrameKind::Camera {
            self.destroy_camera_derived(self.camera_key(key)?)?;
        }
        if self.graph.state(key)?.kind == FrameKind::Area {
            self.destroy_area_derived(self.area_key(key)?)?;
        }
        if self.graph.state(key)?.kind == FrameKind::Sound
            && self
                .sound_frames
                .iter()
                .any(|sound| sound.key.frame() == key)
        {
            self.destroy_sound_derived(self.sound_key(key)?)?;
        }
        if self.graph.state(key)?.kind == FrameKind::Occluder {
            self.destroy_occluder_derived(self.occluder_key(key)?)?;
        }
        if self.graph.state(key)?.kind == FrameKind::Sector {
            self.destroy_sector_derived(crate::scene_ownership::SectorKey(key))?;
        }
        // An emitter uses the model transform carrier without owning a model.
        // Preflight already checked for derived resources and registrations.
        if self.graph.state(key)?.kind == FrameKind::Model
            && self.frames[i].emitor.is_none()
            && self.frames[i].mirror.is_none()
            && !shadow_derived_done
        {
            // Host guard for independently constructed ownership graphs. This
            // is an explicit availability bound, not a recovered native limit.
            if self.destruction_depth >= 64 {
                return Err(ModelError::NestedDestructionUnavailable(key));
            }
            self.destruction_depth += 1;
            let result = self.close(ModelKey(key));
            self.destruction_depth -= 1;
            result?;
            // Model's derived destructor frees its frame-array allocation
            // after Close and before entering the common frame destructor.
            let mi = self.model_index(ModelKey(key))?;
            self.models[mi].frames = Vec::new();
            self.models[mi].native_capacity = 0;
        }
        // morphBase destructor precedes inherited object resource destruction.
        self.frames[i].morph = None;
        if let Some(object) = self.frames[i].object_resources {
            self.loaded_visual_resources
                .as_mut()
                .ok_or(ModelError::VisualBoundsUnavailable(key))?
                .destroy_object(object)
                .map_err(ModelError::LoadedVisual)?;
            self.frames[i].object_resources = None;
            self.frames[i].visual_bounds = None;
        }
        if self.frames[i].lensflare_materials.is_some() {
            let source = self.frames[i]
                .source
                .as_ref()
                .cloned()
                .ok_or(ModelError::VisualBoundsUnavailable(key))?;
            let source_index = self.frames[i]
                .source_index
                .ok_or(ModelError::VisualBoundsUnavailable(key))?;
            let glows = &source.frames[source_index]
                .lensflare
                .as_ref()
                .ok_or(ModelError::VisualBoundsUnavailable(key))?
                .glows;
            while self.frames[i].lensflare_release_cursor
                < self.frames[i].lensflare_materials.as_ref().unwrap().len()
            {
                let slot = self.frames[i].lensflare_release_cursor;
                let material = self.frames[i].lensflare_materials.as_ref().unwrap()[slot];
                self.loaded_visual_resources
                    .as_mut()
                    .ok_or(ModelError::VisualBoundsUnavailable(key))?
                    .release_lensflare_glow_material(&source, glows[slot].material, material)
                    .map_err(ModelError::LoadedVisual)?;
                self.frames[i].lensflare_release_cursor += 1;
            }
            self.frames[i].lensflare_materials = None;
            self.frames[i].lensflare_release_cursor = 0;
        }
        if self.frames[i].projector.is_some() {
            self.release_projector_resources(key)?;
        }
        if let Some(scene) = self.frames[i].mirror.as_ref().and_then(|m| m.scene) {
            self.scene_delete_mirror(scene, key)?;
        }
        self.release_light_sectors(key)?;
        self.graph.destroy_derived(key)?;
        self.remove_frame_name_registration(key)?;
        // Derived teardown precedes base owner removal. The zero-count base
        // destructor removes membership without an additional Release.
        if let Some((owner, position)) = owner_position {
            self.owner_frames_mut(owner)?.swap_remove(position);
            self.frames[i].owner = None;
        }
        self.graph.destroy_base(key)?;
        self.last_destroyed_frame = Some(key);
        self.frames[i].references = 0;
        self.frames[i].alive = false;
        self.frames[i].properties = Vec::new();
        self.frames[i].name_bytes = Vec::new();
        self.frames[i].original_name_bytes = None;
        self.frames[i].dummy_bounds = None;
        self.frames[i].source = None;
        self.frames[i].emitor = None;
        self.frames[i].mirror = None;
        self.frames[i].visual_bounds = None;
        self.frames[i].standalone_visual_object = false;
        self.frames[i].user_data = crate::actor_frames::FrameUserData::Null;
        self.callbacks.remove_slot(key);
        self.sectors.retain(|sector| sector.key.frame() != key);
        Ok(())
    }
    /// Original I3D_model::AddFrame, PC RVA 0x33680 (VA 0x10033680; REA
    /// formed Ghidra body FUN_10033680 in LS3DF.dll
    /// e211c85009440d6c032f2074d79184f074a9a046574648745c2594b4cef178a6,
    /// ev_7a3de2472f0f6fa90b1c7b307831b08f2238b4cb449c582b632f7aa51238ca89;
    /// mafia-re ls3df/I3D/frames/I3d_model.cpp:80-88 at pin 113b5b6).
    /// Confirm-only on this pre-existing port. Order-exact core: AddRef
    /// first (so moving the sole reference through DeleteFromOwner cannot
    /// destroy the frame), DeleteFromOwner, push_back, owner store. Host
    /// ownership-cycle, closing-model, capacity-growth and failure-prefix
    /// guards are disclosed host hardening around that core.
    pub fn add_frame(&mut self, model: ModelKey, key: FrameKey) -> Result<(), ModelError> {
        self.check_scene_frame_available(key)?;
        let mi = self.model_index(model)?;
        let fi = self.frame_index(key)?;
        if self.models[mi].closing {
            return Err(ModelError::CloseIncomplete(model));
        }
        let mut ancestor = Some(crate::scene_ownership::FrameOwner::Model(model));
        while let Some(current) = ancestor {
            if current.root() == key {
                return Err(ModelError::OwnershipCycle);
            }
            ancestor = self.frame(current.root())?.owner;
        }
        if let Some(previous) = self.frames[fi].owner {
            self.check_owner_available(previous)?;
        }
        self.frames[fi]
            .references
            .checked_add(1)
            .filter(|&count| count <= i32::MAX as u32)
            .ok_or(ModelError::ReferenceOverflow(key))?;
        let required = self.models[mi]
            .frames
            .len()
            .checked_add(1)
            .ok_or(ModelError::AllocationOverflow)?;
        if required > self.models[mi].native_capacity {
            let capacity = self.models[mi]
                .native_capacity
                .checked_add(self.models[mi].growth)
                .ok_or(ModelError::AllocationOverflow)?;
            if capacity < required {
                return Err(ModelError::AllocationOverflow);
            }
            let additional = required.saturating_sub(self.models[mi].frames.len());
            self.models[mi]
                .frames
                .try_reserve(additional)
                .map_err(|_| ModelError::AllocationOverflow)?;
        }
        // Original AddFrame increments first, so moving the sole model reference
        // through DeleteFromOwner cannot destroy the frame.
        self.retain(key)?;
        if let Some(previous) = self.frames[fi].owner {
            self.delete_from_owner_key(previous, key)?;
        }
        if self.models[mi].frames.len() >= self.models[mi].native_capacity {
            self.models[mi].native_capacity += self.models[mi].growth;
        }
        self.models[mi].frames.push(key);
        self.frames[fi].owner = Some(model.into());
        Ok(())
    }
    /// Original I3D_model::DeleteFrame, PC RVA 0x33720 (VA 0x10033720; REA
    /// formed Ghidra body FUN_10033720 in LS3DF.dll
    /// e211c85009440d6c032f2074d79184f074a9a046574648745c2594b4cef178a6,
    /// ev_0a4945379b3fe6bd2cf6d09e92e09fd748dc5e590ae49b248e05054089d54327;
    /// mafia-re ls3df/I3D/frames/I3d_model.cpp:90-104 at pin 113b5b6).
    /// Confirm-only on this pre-existing port. Order-exact core: list
    /// remove (swap-remove here), owner NULL, Release on a positive
    /// reference count, I3D_OK; a miss returns the not-found word. Host
    /// deviations, disclosed: a non-member maps to `FrameNotOwned` (not
    /// the native OBJECTNOTFOUND), and the release runs through the
    /// destruction-guarded host path instead of a bare conditional call.
    pub fn delete_frame(&mut self, model: ModelKey, key: FrameKey) -> Result<(), ModelError> {
        let mi = self.model_index(model)?;
        let fi = self.frame_index(key)?;
        if self.models[mi].closing {
            return Err(ModelError::CloseIncomplete(model));
        }
        let position = self.models[mi]
            .frames
            .iter()
            .position(|&k| k == key)
            .ok_or(ModelError::FrameNotOwned { model, frame: key })?;
        if self.frames[fi].references <= 1 {
            self.check_frame_destruction(key)?;
        }
        self.models[mi].frames.swap_remove(position);
        self.frames[fi].owner = None;
        self.release(key)
    }
    /// GetAnimationSet(index), original LS3DF RVA0x33860. Null controller and
    /// unsigned out-of-range index return null. Imported external identities
    /// without a resource owner remain unsupported.
    pub fn original_model_animation_set(
        &self,
        model: ModelKey,
        index: u32,
    ) -> Result<Option<crate::interpolator::AnimSetId>, ModelError> {
        self.model_index(model)?;
        if index >= 8 {
            return Ok(None);
        }
        Ok(self
            .original_model_controller(model)?
            .and_then(|controller| controller.animation_id(index as usize)))
    }
    /// StopAnimation(index), LS3DF33890: only toggle the current slot's enable
    /// flag. Null controller and unsigned out-of-range index do nothing.
    pub fn stop_original_model_animation(
        &mut self,
        model: ModelKey,
        index: u32,
    ) -> Result<(), ModelError> {
        self.model_index(model)?;
        if index >= 8 {
            return Ok(());
        }
        if let Some(controller) = self.original_model_controller_mut(model)? {
            controller.stop_animation(index as usize);
        }
        Ok(())
    }
    /// Destroy the actual controller before forward member ownership release.
    /// An unavailable member destructor retains its successful prefix; the host
    /// cursor prevents releasing that prefix twice. External frame references
    /// survive with hierarchy links and source backing.
    pub fn close(&mut self, model: ModelKey) -> Result<(), ModelError> {
        let mi = self.model_index(model)?;
        self.close_original_model_controller(model)?;
        self.models[mi].lifecycle_epoch = self.models[mi]
            .lifecycle_epoch
            .checked_add(1)
            .ok_or(ModelError::AllocationOverflow)?;
        self.models[mi].closing = true;
        while self.models[mi].close_cursor < self.models[mi].frames.len() {
            let key = self.models[mi].frames[self.models[mi].close_cursor];
            let fi = self.frame_index(key)?;
            if self.frames[fi].references <= 1 {
                self.check_frame_destruction(key)?;
            }
            self.frames[fi].owner = None;
            if let Err(error) = self.release(key) {
                // The unsupported current slot still belongs to this pending
                // host Close, including a nested model with a completed prefix.
                self.frames[fi].owner = Some(model.into());
                return Err(error);
            }
            self.models[mi].close_cursor += 1;
        }
        self.models[mi].frames.clear();
        self.models[mi].skin_pose = None;
        self.models[mi].skin_pose_error = None;
        self.models[mi].morph_poses.clear();
        self.models[mi].close_cursor = 0;
        self.models[mi].closing = false;
        // PC Close33500 releases filename only after the forward frame loop.
        if let Some(filename) = self.models[mi].filename {
            let record = self.filenames[filename.slot]
                .as_mut()
                .ok_or(ModelError::UnknownFilename(filename))?;
            record.references -= 1;
            if record.references <= 0 {
                self.filenames[filename.slot] = None;
            }
            self.models[mi].filename = None;
        }
        self.graph.discard_hr_bound_vol(model.root())?;
        Ok(())
    }
    /// LS3DF RVA 0x33480 `I3D_model::~I3D_model`
    /// (mafia-re ls3df/I3D/frames/I3d_model.cpp:25-30). Evidenced original
    /// name (PS2 build; file notes names are the PS2 build unless noted).
    /// Probe verified a formed Ghidra body (FUN_10033480, Close call);
    /// already ledger-credited (frozen port `LS3DF bounded model Close and
    /// destruction`): NO overlay entry here. Confirm-only destructor. The body is exactly
    /// `Close()`; native operator delete is host tombstone policy (stable
    /// keys are never reused, dead roots fail `model_index` via the alive
    /// frame guard). This releases the Model-kind root through the normal
    /// `release` path, which runs `Close` exactly once at the final release:
    /// a destroy call on a live-referenced root only drops one reference and
    /// defers `Close` to the last release (no double epoch). A root with outstanding external references only
    /// drops one reference and stays live (disclosed host safety; native
    /// `delete` would free regardless).
    pub fn destroy_model(&mut self, model: ModelKey) -> Result<(), ModelError> {
        self.model_index(model)?;
        self.release(model.root())?;
        Ok(())
    }
    pub fn lifecycle_epoch(&self, model: ModelKey) -> Result<u64, ModelError> {
        Ok(self.models[self.model_index(model)?].lifecycle_epoch)
    }
    pub fn world_matrix(&mut self, key: FrameKey) -> Result<SMatrix, ModelError> {
        self.frame_index(key)?;
        Ok(self.graph.world_matrix(key)?)
    }
    pub fn frame_world_position(&mut self, key: FrameKey) -> Result<[f32; 3], ModelError> {
        self.frame_index(key)?;
        Ok(self.graph.frame_world_position(key)?)
    }
    /// The inline `I3D_frame::GetPos` read (see
    /// [`I3dFrameGraph::frame_local_position`]).
    pub fn frame_local_position(&self, key: FrameKey) -> Result<[f32; 3], ModelError> {
        self.frame_index(key)?;
        Ok(self.graph.frame_local_position(key)?)
    }
    /// The inline `I3D_frame::GetDir` read, rebuilding a stale local matrix
    /// (see [`I3dFrameGraph::frame_local_direction`]).
    pub fn frame_local_direction(&mut self, key: FrameKey) -> Result<[f32; 3], ModelError> {
        self.frame_index(key)?;
        Ok(self.graph.frame_local_direction(key)?)
    }
    pub fn frame_world_direction(&mut self, key: FrameKey) -> Result<[f32; 3], ModelError> {
        self.frame_index(key)?;
        Ok(self.graph.frame_world_direction(key)?)
    }
    pub fn set_frame_position(
        &mut self,
        key: FrameKey,
        position: [f32; 3],
    ) -> Result<(), ModelError> {
        self.frame_index(key)?;
        self.graph.assign_position(key, position)?;
        Ok(())
    }
    pub fn set_frame_direction(
        &mut self,
        key: FrameKey,
        direction: [f32; 3],
        roll: f32,
    ) -> Result<(), ModelError> {
        self.frame_index(key)?;
        self.graph.set_direction(key, direction, roll)?;
        Ok(())
    }
    /// `I3D_visual::GetRenderMatrix` (LS3DF 0x1002ad00): identity for a
    /// `VISF_WORLD_SPACE` visual without reading the frame matrix, else the
    /// 0x20-gated world matrix.
    pub fn visual_render_matrix(&mut self, key: FrameKey) -> Result<SMatrix, ModelError> {
        self.frame_index(key)?;
        Ok(self.graph.visual_render_matrix(key)?)
    }
    pub fn storage_bytes(&self) -> Result<usize, ModelError> {
        let mut size = self.graph.storage_bytes()?;
        let mut add = |n: usize| {
            size = size.checked_add(n).ok_or(ModelError::AllocationOverflow)?;
            Ok::<_, ModelError>(())
        };
        add(self
            .frames
            .capacity()
            .checked_mul(std::mem::size_of::<LoadedFrame>())
            .ok_or(ModelError::AllocationOverflow)?)?;
        add(self
            .models
            .capacity()
            .checked_mul(std::mem::size_of::<LoadedModel>())
            .ok_or(ModelError::AllocationOverflow)?)?;
        add(self
            .actor_data_records
            .capacity()
            .checked_mul(std::mem::size_of::<crate::actor_frames::ActorDataRecord>())
            .ok_or(ModelError::AllocationOverflow)?)?;
        add(self
            .scenes
            .capacity()
            .checked_mul(std::mem::size_of::<crate::scene_ownership::SceneFrameOwner>())
            .ok_or(ModelError::AllocationOverflow)?)?;
        add(self
            .sectors
            .capacity()
            .checked_mul(std::mem::size_of::<crate::scene_ownership::SectorFrame>())
            .ok_or(ModelError::AllocationOverflow)?)?;
        for scene in &self.scenes {
            add(scene
                .frames
                .capacity()
                .checked_mul(std::mem::size_of::<FrameKey>())
                .ok_or(ModelError::AllocationOverflow)?)?;
        }
        add(self
            .filenames
            .capacity()
            .checked_mul(std::mem::size_of::<Option<ModelFileName>>())
            .ok_or(ModelError::AllocationOverflow)?)?;
        for filename in self.filenames.iter().flatten() {
            add(filename.bytes.capacity())?;
        }
        if let Some(owner) = &self.loaded_visual_resources {
            // Backing payloads dominate CPU resource storage. Manager/descriptor
            // map allocator overhead is not represented by this estimate.
            add(owner.backend().graphics_bytes())?;
            add(owner.backend().decoded_texture_bytes())?;
        }
        for f in &self.frames {
            add(f.name_bytes.capacity())?;
            if let Some(original) = &f.original_name_bytes {
                add(original.capacity())?;
            }
            add(f.properties.capacity())?;
            if let Some(morph) = &f.morph {
                add(morph.weights.storage_bytes())?;
            }
            if let Some(materials) = &f.lensflare_materials {
                add(materials
                    .capacity()
                    .checked_mul(std::mem::size_of::<crate::visual_resources::MaterialKey>())
                    .ok_or(ModelError::AllocationOverflow)?)?;
            }
            if let Some(mirror) = &f.mirror {
                add(mirror
                    .verts
                    .capacity()
                    .checked_mul(std::mem::size_of::<[f32; 3]>())
                    .ok_or(ModelError::AllocationOverflow)?)?;
                add(mirror
                    .faces
                    .capacity()
                    .checked_mul(std::mem::size_of::<[u16; 3]>())
                    .ok_or(ModelError::AllocationOverflow)?)?;
                add(mirror
                    .copies
                    .capacity()
                    .checked_mul(std::mem::size_of::<FrameKey>())
                    .ok_or(ModelError::AllocationOverflow)?)?;
            }
        }
        for m in &self.models {
            if let Some(crate::model_animation_runtime::OriginalModelController::Owned(
                controller,
            )) = &m.original_ipol_set
            {
                // Shared animation resources/payloads are charged by their
                // resource owner, separately from this model-owned controller.
                add(controller
                    .storage_bytes()
                    .ok_or(ModelError::AllocationOverflow)?)?;
            }
            add(m
                .frames
                .capacity()
                .checked_mul(std::mem::size_of::<FrameKey>())
                .ok_or(ModelError::AllocationOverflow)?)?;
            add(m
                .morph_poses
                .capacity()
                .checked_mul(std::mem::size_of::<Option<MorphPose>>())
                .ok_or(ModelError::AllocationOverflow)?)?;
            for morph in m.morph_poses.iter().flatten() {
                add(morph
                    .storage_bytes()
                    .ok_or(ModelError::AllocationOverflow)?)?;
            }
            if let Some(pose) = &m.skin_pose {
                add(pose.storage_bytes().ok_or(ModelError::AllocationOverflow)?)?;
            }
        }
        Ok(size)
    }
}

/// Filename scan/rewrite from LoadHierarchy603e0, restricted to the provider's
/// admitted ASCII domain. The native scan excludes a dot at indices zero/one.
fn original_static_geometry_path(filename: &[u8]) -> Result<String, ModelError> {
    if filename.is_empty() {
        return Err(ModelError::NativeModelOpenResult(0x80000007));
    }
    if !filename.is_ascii() {
        return Err(ModelError::OriginalModelOpenUnavailable(
            "non-ASCII source path",
        ));
    }
    let prefix = &filename[..filename.len().min(269)];
    let dot = prefix
        .iter()
        .rposition(|&byte| byte == b'.')
        .filter(|&index| index >= 2)
        .ok_or(ModelError::NativeModelOpenResult(0x80000007))?;
    if prefix[dot..].eq_ignore_ascii_case(b".4ds") {
        return Err(ModelError::NativeModelOpenResult(0x80000007));
    }
    if dot > 265 {
        return Err(ModelError::OriginalModelOpenUnavailable(
            "native path rewrite exceeds filename buffer",
        ));
    }
    let mut path = String::from_utf8(prefix[..dot].to_vec()).unwrap();
    path.push_str(".4ds");
    Ok(path)
}

/// A failure retains every frame already constructed and owned by the model.
#[derive(Debug)]
pub struct ModelLoadFailure {
    pub error: ModelError,
    pub partial: Box<MaterializedModel>,
}
impl fmt::Display for ModelLoadFailure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.error.fmt(f)
    }
}
impl std::error::Error for ModelLoadFailure {}
#[derive(Debug)]
pub struct MaterializedModel {
    identity: Arc<()>,
    source: Arc<Model>,
    arena: ModelArena,
    root: ModelKey,
    source_frame_keys: Vec<FrameKey>,
    skin_pose: Option<SinglemeshPose>,
    morph_poses: Vec<Option<MorphPose>>,
    complete: bool,
    content_epoch: u64,
    transferred_frames: usize,
}
impl MaterializedModel {
    /// Parsed, complete common records only; names/properties retain original
    /// bytes. Native file I/O, animation, derived mesh allocation and other
    /// frame variants are outside this materialization boundary.
    pub fn from_parsed(source: Arc<Model>) -> Result<Self, ModelLoadFailure> {
        let mut arena = ModelArena::default();
        // A fresh arena always has room for its first stable identity. Allocation
        // failure remains explicit rather than creating an empty successful model.
        let root = match arena.create_model() {
            Ok(root) => root,
            Err(error) => {
                return Err(ModelLoadFailure {
                    error,
                    partial: Box::new(Self {
                        identity: Arc::new(()),
                        source,
                        arena,
                        root: ModelKey(FrameKey(0)),
                        source_frame_keys: Vec::new(),
                        skin_pose: None,
                        morph_poses: Vec::new(),
                        complete: false,
                        content_epoch: 0,
                        transferred_frames: 0,
                    }),
                });
            }
        };
        let mut result = Self {
            identity: Arc::new(()),
            source,
            arena,
            root,
            source_frame_keys: Vec::new(),
            skin_pose: None,
            morph_poses: Vec::new(),
            complete: false,
            content_epoch: 0,
            transferred_frames: 0,
        };
        for index in 0..result.source.frames.len() {
            if let Err(error) = result.load_frame(index) {
                let error = result.transfer_loaded_frames().err().unwrap_or(error);
                return Err(ModelLoadFailure {
                    error,
                    partial: Box::new(result),
                });
            }
        }
        if let Err(error) = result.resolve_targets() {
            let error = result.transfer_loaded_frames().err().unwrap_or(error);
            return Err(ModelLoadFailure {
                error,
                partial: Box::new(result),
            });
        }
        if let Err(error) = result.transfer_loaded_frames() {
            return Err(ModelLoadFailure {
                error,
                partial: Box::new(result),
            });
        }
        if let Err(error) = result.arena.mark_loaded_model_root(root.root()) {
            return Err(ModelLoadFailure {
                error,
                partial: Box::new(result),
            });
        }
        result.complete = true;
        Ok(result)
    }
    fn load_frame(&mut self, index: usize) -> Result<(), ModelError> {
        self.arena.load_parsed_frame(
            &self.source,
            &mut self.source_frame_keys,
            &mut self.morph_poses,
            index,
            None,
        )
    }
    fn resolve_targets(&mut self) -> Result<(), ModelError> {
        for (index, source) in self.source.frames.iter().enumerate() {
            if let Some(record) = &source.target {
                let state = I3dTargetState::from_parsed_fields(
                    record.flags,
                    &record.frame_indices,
                    &self.source_frame_keys,
                )
                .map_err(ModelError::Target)?;
                self.arena
                    .graph
                    .apply_target_load_image_state(self.source_frame_keys[index], state)?;
            }
        }
        Ok(())
    }
    fn transfer_loaded_frames(&mut self) -> Result<(), ModelError> {
        while self.transferred_frames < self.source_frame_keys.len() {
            let key = self.source_frame_keys[self.transferred_frames];
            if self.arena.graph.links(key)?.parent.is_none() {
                self.arena.link_frame(key, Some(self.root.root()), 0)?;
            }
            self.arena.add_frame(self.root, key)?;
            self.arena.release(key)?;
            self.transferred_frames += 1;
        }
        Ok(())
    }
    pub fn is_complete(&self) -> bool {
        self.complete
            && self
                .lifecycle_epoch()
                .is_ok_and(|epoch| epoch == self.content_epoch)
            && self
                .arena
                .model(self.root)
                .is_ok_and(|model| model.frames.len() == self.source_frame_keys.len())
            && self.source_frame_keys.iter().all(|&key| {
                self.arena
                    .frame(key)
                    .is_ok_and(|frame| frame.owner == Some(self.root.into()))
            })
    }
    /// Content epoch also changes when callers close the low-level arena.
    pub fn lifecycle_epoch(&self) -> Result<u64, ModelError> {
        self.arena.lifecycle_epoch(self.root)
    }
    /// Close this parsed host materialization. External playback must be dropped
    /// first by its owner; this adapter does not own the original model controller.
    /// On failure the previous renderable pose and binding identity are invalid.
    pub fn close(&mut self) -> Result<(), ModelError> {
        self.complete = false;
        self.identity = Arc::new(());
        self.skin_pose = None;
        // Failed intake may still own creator references not yet transferred.
        // Keep their keys until adoption and Close both succeed.
        self.transfer_loaded_frames()?;
        self.arena.close(self.root)?;
        self.morph_poses.clear();
        self.source_frame_keys.clear();
        self.transferred_frames = 0;
        Ok(())
    }
    /// Close before loading a new parsed source into the same root identity.
    /// This is not native file Open: filename sharing, I/O and fast-find naming
    /// remain separate. Failed intake retains its successfully owned prefix.
    pub fn reopen_from_parsed(&mut self, source: Arc<Model>) -> Result<(), ModelError> {
        self.close()?;
        self.source = source;
        for index in 0..self.source.frames.len() {
            if let Err(error) = self.load_frame(index) {
                return Err(self.transfer_loaded_frames().err().unwrap_or(error));
            }
        }
        if let Err(error) = self.resolve_targets() {
            return Err(self.transfer_loaded_frames().err().unwrap_or(error));
        }
        self.transfer_loaded_frames()?;
        self.arena.mark_loaded_model_root(self.root.root())?;
        self.content_epoch = self.lifecycle_epoch()?;
        self.complete = true;
        Ok(())
    }
    pub fn source(&self) -> &Arc<Model> {
        &self.source
    }
    #[cfg(test)]
    pub(crate) fn identity(&self) -> &Arc<()> {
        &self.identity
    }
    pub(crate) fn mark_animated(&mut self, frame: FrameKey) -> Result<(), ModelError> {
        self.arena.graph.mark_animated(frame)?;
        Ok(())
    }
    pub(crate) fn apply_animation_sample(
        &mut self,
        sample: crate::skeletal_animation::SampledFrame,
    ) -> Result<(), ModelError> {
        self.skin_pose = None;
        if let Some(position) = sample.position {
            self.arena.graph.assign_position(sample.frame, position)?;
        }
        if let Some(rotation) = sample.rotation {
            self.arena
                .graph
                .apply_evaluated_rotation(sample.frame, rotation)?;
        }
        Ok(())
    }
    pub(crate) fn update_animation_model(&mut self) -> Result<(), ModelError> {
        self.skin_pose = None;
        self.arena.update_frame(self.root.root())?;
        Ok(())
    }
    pub fn root(&self) -> FrameKey {
        self.root.root()
    }
    pub fn model_key(&self) -> ModelKey {
        self.root
    }
    pub fn source_frame_keys(&self) -> &[FrameKey] {
        &self.source_frame_keys
    }
    pub fn arena(&self) -> &ModelArena {
        &self.arena
    }
    pub fn arena_mut(&mut self) -> &mut ModelArena {
        &mut self.arena
    }
    pub fn world_matrices(&mut self) -> Result<Vec<SMatrix>, ModelError> {
        if !self.is_complete() {
            return Err(ModelError::IncompleteModel);
        }
        self.source_frame_keys
            .iter()
            .map(|&key| self.arena.world_matrix(key))
            .collect()
    }
    /// Sample one explicitly bound position/rotation animation at an admitted
    /// time, apply its evaluator writes, then execute the model hierarchy update.
    /// This host inspection adapter does not create original controller/resource
    /// ownership, advance IPol time, blend slots, or dispatch boundary events.
    /// Sampling is preflighted before any writes. After writes begin, unavailable
    /// graph work preserves its prefix and discards the old renderable pose.
    pub fn evaluate_skeletal_animation(
        &mut self,
        animation: &crate::skeletal_animation::SkeletalAnimation,
        current_ms: u32,
    ) -> Result<(), ModelError> {
        if !self.is_complete()
            || !Arc::ptr_eq(&self.source, animation.model())
            || animation.bindings().iter().any(|binding| {
                self.source_frame_keys.get(binding.frame_index) != Some(&binding.frame)
            })
        {
            return Err(ModelError::AnimationIdentity);
        }
        let samples = animation
            .sample(current_ms)
            .map_err(ModelError::Animation)?;
        self.skin_pose = None;
        for sample in samples {
            if let Some(position) = sample.position {
                self.arena.graph.assign_position(sample.frame, position)?;
            }
            if let Some(rotation) = sample.rotation {
                self.arena
                    .graph
                    .apply_evaluated_rotation(sample.frame, rotation)?;
            }
        }
        self.arena.update_frame(self.root.root())?;
        Ok(())
    }
    /// Build an immutable first-LOD CPU skin pose from the unchanged source and
    /// the owned Joint hierarchy, including the populated-definition bounds
    /// calculation before deformation. This does not bind an animation or
    /// implement native vertex-buffer management and rendering.
    pub fn prepare_skin_pose(&mut self) -> Result<(), ModelError> {
        if !self.is_complete() {
            return Err(ModelError::SkinPose(SkinPoseError::Source(
                "incomplete model",
            )));
        }
        self.skin_pose = None;
        if self
            .source
            .frames
            .iter()
            .any(|frame| matches!(frame.visual, Some(2 | 3)))
        {
            self.skin_pose = Some(
                SinglemeshPose::build(
                    &self.source,
                    &self.source_frame_keys,
                    &mut self.arena.graph,
                    &mut self.morph_poses,
                )
                .map_err(ModelError::SkinPose)?,
            );
        }
        Ok(())
    }
    pub fn skin_pose(&self) -> Option<&SinglemeshPose> {
        self.is_complete()
            .then_some(self.skin_pose.as_ref())
            .flatten()
    }
    /// Additional owned storage; shared source Arc<Model> payloads are charged
    /// by the caller, including any old backing retained by surviving frames.
    /// Arc handles are already included in the frame allocation size.
    pub fn storage_bytes(&self) -> Result<usize, ModelError> {
        let bytes = self
            .arena
            .storage_bytes()?
            .checked_add(
                self.source_frame_keys
                    .capacity()
                    .checked_mul(std::mem::size_of::<FrameKey>())
                    .ok_or(ModelError::AllocationOverflow)?,
            )
            .ok_or(ModelError::AllocationOverflow)?;
        let mut bytes = bytes
            .checked_add(
                self.morph_poses
                    .capacity()
                    .checked_mul(std::mem::size_of::<Option<MorphPose>>())
                    .ok_or(ModelError::AllocationOverflow)?,
            )
            .ok_or(ModelError::AllocationOverflow)?;
        for morph in self.morph_poses.iter().flatten() {
            bytes = bytes
                .checked_add(
                    morph
                        .storage_bytes()
                        .ok_or(ModelError::AllocationOverflow)?,
                )
                .ok_or(ModelError::AllocationOverflow)?;
        }
        bytes
            .checked_add(match &self.skin_pose {
                Some(pose) => pose.storage_bytes().ok_or(ModelError::AllocationOverflow)?,
                None => 0,
            })
            .ok_or(ModelError::AllocationOverflow)
    }
}

#[cfg(test)]
mod original_controller_admission_tests {
    use super::*;
    #[test]
    fn original_active_controller_is_not_replaced_by_host_playback_or_cleared() {
        let mut arena = ModelArena::default();
        let model = arena.create_model().unwrap();
        arena.stop_original_model_animation(model, 0).unwrap();
        for index in [0, 7, 8, u32::MAX] {
            assert_eq!(arena.original_model_animation_set(model, index), Ok(None));
        }
        let i = arena.model_index(model).unwrap();
        let epoch = arena.models[i].lifecycle_epoch;
        arena.models[i].original_ipol_set = Some(
            crate::model_animation_runtime::OriginalModelController::External(
                crate::scene_tick::InterpolatorId(7),
            ),
        );
        arena.stop_original_model_animation(model, 8).unwrap();
        assert_eq!(
            arena.original_model_animation_set(model, 0),
            Err(ModelError::UnsupportedActiveModelController(model))
        );
        for index in [8, u32::MAX] {
            assert_eq!(arena.original_model_animation_set(model, index), Ok(None));
        }
        assert_eq!(
            arena.stop_original_model_animation(model, 0),
            Err(ModelError::UnsupportedActiveModelController(model))
        );
        assert_eq!(
            arena.close(model),
            Err(ModelError::UnsupportedActiveModelController(model))
        );
        assert!(matches!(
            SharedAnimationModel::borrow(&mut arena, model),
            Err(ModelError::UnsupportedActiveModelController(key)) if key == model
        ));
        assert!(matches!(
            arena.models[i].original_ipol_set,
            Some(
                crate::model_animation_runtime::OriginalModelController::External(
                    crate::scene_tick::InterpolatorId(7)
                )
            )
        ));
        assert_eq!(arena.models[i].lifecycle_epoch, epoch);
        assert!(!arena.models[i].closing);
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    pub(crate) fn frame(kind: u8, parent: Option<usize>, position: [f32; 3]) -> lhr_assets::Frame {
        lhr_assets::Frame {
            kind,
            visual: (kind == 1).then_some(0),
            render_flags: 0x40,
            logic_flags: 0x21,
            culling: 0x11,
            name: "fixture".into(),
            name_bytes: b"fixture".to_vec(),
            properties: vec![0xff, 0, 0x80],
            dummy_bounds: (kind == 6).then_some([[0.; 3], [1.; 3]]),
            light: None,
            joint: None,
            skin: None,
            morph: None,
            lensflare: None,
            mirror: None,
            target: None,
            occluder: None,
            sector: None,
            parent,
            position,
            scale: [1.; 3],
            rotation_wxyz: [1., 0., 0., 0.],
            instance: None,
            lods: Vec::new(),
        }
    }
    #[test]
    fn frame_progress_reborrows_live_links_and_keeps_untransferred_stop_prefix() {
        crate::native_precision::Pc24PrecisionState::default().run(|| {
            let source = Arc::new(Model {
                materials: vec![],
                frames: vec![
                    frame(6, None, [1.0, 0.0, 0.0]),
                    frame(6, Some(0), [2.0, 0.0, 0.0]),
                    frame(6, Some(1), [3.0, 0.0, 0.0]),
                ],
            });
            let mut arena = ModelArena::default();
            let model = arena.create_model().unwrap();
            let identity = arena.lookup_reference(model.root());
            let mut reports = Vec::new();
            let mut marker = None;
            let mut reached = Vec::new();
            let failure = arena
                .load_parsed_into_model_for_root_reporting(
                    model,
                    source.clone(),
                    None,
                    &[],
                    &mut |arena, index| {
                        assert_eq!(arena.lookup_reference(model.root()), identity);
                        reached = arena
                            .frames
                            .iter()
                            .filter(|loaded| {
                                loaded.alive
                                    && loaded
                                        .source
                                        .as_ref()
                                        .is_some_and(|owner| Arc::ptr_eq(owner, &source))
                            })
                            .map(|loaded| loaded.key)
                            .collect();
                        assert_eq!(reached.len(), index);
                        assert!(arena.model(model).unwrap().frames.is_empty());
                        assert_eq!(arena.links(model.root()).unwrap().child, None);
                        for &key in &reached {
                            assert_eq!(arena.frame(key).unwrap().references, 1);
                            assert_eq!(arena.frame(key).unwrap().owner, None);
                        }
                        reports.push(index);
                        match index {
                            0 => {
                                let key = arena.create_dummy_frame().unwrap();
                                arena.set_frame_property(key, Some(b"frame-zero")).unwrap();
                                marker = Some(key);
                            }
                            1 => {
                                let key = marker.unwrap();
                                assert_eq!(
                                    arena.frame_property_or_empty(key).unwrap(),
                                    b"frame-zero"
                                );
                                arena.set_frame_property(key, Some(b"frame-one")).unwrap();
                                assert_eq!(
                                    arena.frame_world_position(reached[0]).unwrap(),
                                    [1.0, 0.0, 0.0]
                                );
                                arena
                                    .set_frame_position(reached[0], [7.0, 0.0, 0.0])
                                    .unwrap();
                            }
                            2 => {
                                assert_eq!(
                                    arena.frame_property_or_empty(marker.unwrap()).unwrap(),
                                    b"frame-one"
                                );
                                assert_eq!(
                                    arena.links(reached[0]).unwrap().child,
                                    Some(reached[1])
                                );
                                assert_eq!(
                                    arena.links(reached[1]).unwrap().parent,
                                    Some(reached[0])
                                );
                                assert_eq!(
                                    arena.frame_world_position(reached[1]).unwrap(),
                                    [9.0, 0.0, 0.0]
                                );
                                arena
                                    .set_frame_property(reached[1], Some(b"stopped"))
                                    .unwrap();
                                return Err(ModelError::LoadCallback("frame-stop".into()));
                            }
                            other => panic!("unexpected frame callback: {other}"),
                        }
                        Ok(())
                    },
                )
                .unwrap_err();
            assert_eq!(failure.error, ModelError::LoadCallback("frame-stop".into()));
            assert_eq!(reports, [0, 1, 2]);
            assert_eq!(failure.partial.model(), model);
            assert_eq!(failure.partial.frames(), reached);
            assert_eq!(failure.partial.transferred_frames(), 0);
            assert!(arena.model(model).unwrap().frames.is_empty());
            assert_eq!(arena.links(model.root()).unwrap().child, None);
            assert_eq!(
                arena.frame_world_position(reached[1]).unwrap(),
                [9.0, 0.0, 0.0]
            );
            assert_eq!(
                arena.frame_property_or_empty(reached[1]).unwrap(),
                b"stopped"
            );
            assert_eq!(
                arena.frame_property_or_empty(marker.unwrap()).unwrap(),
                b"frame-one"
            );
            assert_eq!(arena.live_frame_count(), 4);
            for (index, &key) in reached.iter().enumerate() {
                let loaded = arena.frame(key).unwrap();
                assert_eq!(loaded.source_index, Some(index));
                assert_eq!(loaded.references, 1);
                assert_eq!(loaded.owner, None);
                assert!(Arc::ptr_eq(loaded.source.as_ref().unwrap(), &source));
            }
            for key in reached.into_iter().rev() {
                arena.release(key).unwrap();
            }
            arena.release(marker.unwrap()).unwrap();
            arena.release(model.root()).unwrap();
            assert_eq!(arena.live_frame_count(), 0);
        });
    }
    #[test]
    fn rva_0x1be40_link_sector_moves_scene_ring() {
        // LS3DF RVA 0x1be40 (VA 0x1001be40): LinkTo sector EnumProc over the
        // owned sector scene ring; other kinds are missing sector records.
        let mut arena = ModelArena::default();
        let scene = arena.construct_scene_owner_prefix().unwrap();
        let sector = arena.create_sector_frame().unwrap();
        arena
            .link_sector_scene_ring(sector.frame(), Some(scene))
            .unwrap();
        assert_eq!(arena.sector(sector).unwrap().scene, Some(scene));
        arena.link_sector_scene_ring(sector.frame(), None).unwrap();
        assert_eq!(arena.sector(sector).unwrap().scene, None);
        let dummy = arena.create_dummy_frame().unwrap();
        assert!(arena.link_sector_scene_ring(dummy, Some(scene)).is_err());
    }
    #[test]
    fn rva_0x1be60_link_occluder_moves_scene_ring() {
        // LS3DF RVA 0x1be60 (VA 0x1001be60): LinkTo occluder EnumProc over
        // the owned occluder scene ring; unregistered frames stay errors.
        let mut arena = ModelArena::default();
        let scene = arena.construct_scene_owner_prefix().unwrap();
        let occluder = arena.create_occluder().unwrap();
        arena
            .link_occluder_scene_ring(occluder.frame(), Some(scene))
            .unwrap();
        assert_eq!(arena.occluder(occluder).unwrap().scene, Some(scene));
        arena
            .link_occluder_scene_ring(occluder.frame(), None)
            .unwrap();
        assert_eq!(arena.occluder(occluder).unwrap().scene, None);
        let sector = arena.create_sector_frame().unwrap();
        assert!(arena
            .link_occluder_scene_ring(sector.frame(), Some(scene))
            .is_err());
    }
    #[test]
    fn rva_0x1be80_link_area_moves_scene_ring() {
        // LS3DF RVA 0x1be80 (VA 0x1001be80): LinkTo area EnumProc over the
        // owned area scene ring; unregistered frames stay errors.
        let mut arena = ModelArena::default();
        let scene = arena.construct_scene_owner_prefix().unwrap();
        let area = arena.create_area().unwrap();
        arena
            .link_area_scene_ring(area.frame(), Some(scene))
            .unwrap();
        assert_eq!(arena.area(area).unwrap().scene, Some(scene));
        arena.link_area_scene_ring(area.frame(), None).unwrap();
        assert_eq!(arena.area(area).unwrap().scene, None);
        let dummy = arena.create_dummy_frame().unwrap();
        assert!(arena.link_area_scene_ring(dummy, Some(scene)).is_err());
    }
    #[test]
    fn frame_name_collapses_null_to_empty() {
        // Working name for inlined I3D_frame::GetName (I3D.h:583-587): no
        // LS3DF FUNCTION address exists (only Game.exe 0x47ad00, unclaimed).
        let mut arena = ModelArena::default();
        let model = arena.create_model().unwrap();
        let root = model.root();
        assert_eq!(arena.frame_name_or_empty(root).unwrap(), b"");
        arena.set_frame_name(root, Some(b"m")).unwrap();
        assert_eq!(arena.frame_name_or_empty(root).unwrap(), b"m");
    }
    #[test]
    fn frame_orig_name_collapses_missing_to_empty() {
        // Working name for inlined I3D_frame::GetOrigName (I3D.h:589-592):
        // no LS3DF FUNCTION address is recorded at all.
        let mut arena = ModelArena::default();
        let model = arena.create_model().unwrap();
        let root = model.root();
        assert_eq!(arena.frame_orig_name_or_empty(root).unwrap(), b"");
        arena.set_frame_name(root, Some(b"m")).unwrap();
        assert_eq!(arena.frame_orig_name_or_empty(root).unwrap(), b"m");
    }
    #[test]
    fn mirror_visual_loads_state_and_releases_cleanly_on_close() {
        let mut mirror_frame = frame(1, None, [1., 2., 3.]);
        mirror_frame.visual = Some(8);
        mirror_frame.render_flags = 0x10;
        mirror_frame.logic_flags = 0x00;
        mirror_frame.mirror = Some(lhr_assets::MirrorRecord {
            bbox_min: [-1.0, -2.0, -3.0],
            bbox_max: [1.0, 2.0, 3.0],
            bsphere_pos: [0.0, 0.5, 0.0],
            bsphere_radius: 3.75,
            view_box: [
                1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1.,
            ],
            color: [0.25, 0.5, 0.75],
            range: 100.0,
            vertices: vec![[-1.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 2.0, 0.0]],
            faces: vec![[0, 1, 2]],
        });
        let source = Arc::new(Model {
            materials: vec![],
            frames: vec![mirror_frame],
        });
        let mut arena = ModelArena::default();
        let model = arena.create_model().unwrap();
        let key = arena
            .load_parsed_into_model(model, source)
            .unwrap()
            .frames()[0];
        let state = arena.mirror_state(key).unwrap();
        assert_eq!(state.verts.len(), 3);
        assert_eq!(state.faces.len(), 1);
        assert_eq!(state.color, [0.25, 0.5, 0.75]);
        assert_eq!(state.range, 100.0);
        assert!(state.has_view_box());
        assert!(!state.is_prepared());
        assert_eq!(
            arena.state(key).unwrap().visual_flags & crate::frame_mirror::VISF_BOUND_VALID,
            crate::frame_mirror::VISF_BOUND_VALID
        );
        let bytes_while_live = arena.storage_bytes().unwrap();
        arena.close(model).unwrap();
        assert!(arena.frame(key).is_err());
        let bytes_after_close = arena.storage_bytes().unwrap();
        assert!(bytes_after_close < bytes_while_live);
    }
    #[test]
    fn frame_property_reads_first_nul_terminated_prefix() {
        // Working name for inlined I3D_frame::GetProperty (I3D.h:625-630,
        // game-build branch): no LS3DF FUNCTION address and no Game.exe copy
        // exist; only the setter has one (RVA 0x1c700).
        let mut arena = ModelArena::default();
        let model = arena.create_model().unwrap();
        let root = model.root();
        assert_eq!(arena.frame_property_or_empty(root).unwrap(), b"");
        arena.set_frame_property(root, Some(b"prop\0tail")).unwrap();
        assert_eq!(arena.frame_property_or_empty(root).unwrap(), b"prop");
        arena.set_frame_property(root, Some(b"")).unwrap();
        assert_eq!(arena.frame_property_or_empty(root).unwrap(), b"");
        assert!(arena.frame_property_or_empty(FrameKey(u32::MAX)).is_err());
    }
    #[test]
    fn frame_user_data_word_reports_raw_word_or_unsupported() {
        // Working name for inlined I3D_frame::GetData (I3D.h:595-600): no
        // LS3DF FUNCTION address and no Game.exe copy exist.
        let mut arena = ModelArena::default();
        let model = arena.create_model().unwrap();
        let root = model.root();
        assert_eq!(arena.frame_user_data_word(root).unwrap(), Some(0));
        arena
            .set_user_data(
                root,
                crate::actor_frames::FrameUserData::ExternalRecord(0x1234),
            )
            .unwrap();
        assert_eq!(arena.frame_user_data_word(root).unwrap(), Some(0x1234));
        arena
            .set_user_data(root, crate::actor_frames::FrameUserData::Opaque)
            .unwrap();
        assert_eq!(arena.frame_user_data_word(root).unwrap(), None);
        assert!(arena.frame_user_data_word(FrameKey(u32::MAX)).is_err());
    }
    #[test]
    fn model_file_name_collapses_absent_to_empty() {
        // Working name for inlined I3D_model::GetFileName (I3D.h:5078-5082):
        // no LS3DF FUNCTION address exists (only Game.exe 0x47adc0).
        let mut arena = ModelArena::default();
        let model = arena.create_model().unwrap();
        assert_eq!(arena.model_file_name_or_empty(model).unwrap(), b"");
        assert!(arena
            .model_file_name_or_empty(ModelKey(FrameKey(u32::MAX)))
            .is_err());
    }
    #[test]
    fn lensflare_owns_live_source_and_material_associations_until_close() {
        let mut glow = frame(1, None, [1., 2., 3.]);
        glow.visual = Some(6);
        glow.render_flags = 0;
        glow.lensflare = Some(lhr_assets::LensflareRecord {
            glows: vec![lhr_assets::LensflareGlowRecord {
                position: 0.25,
                material: 0,
            }],
        });
        let source = Arc::new(Model {
            materials: vec![],
            frames: vec![glow],
        });
        let mut arena = ModelArena::default();
        let first = arena.create_model().unwrap();
        let second = arena.create_model().unwrap();
        let first_frame = arena
            .load_parsed_into_model(first, source.clone())
            .unwrap()
            .frames()[0];
        let second_frame = arena
            .load_parsed_into_model(second, source.clone())
            .unwrap()
            .frames()[0];
        assert_eq!(arena.state(first_frame).unwrap().kind, FrameKind::Lensflare);
        assert_eq!(
            arena.lensflare_source(first_frame).unwrap().0.glows[0].position,
            0.25
        );
        assert_eq!(
            arena.frames[arena.frame_index(first_frame).unwrap()]
                .visual_bounds
                .unwrap()
                .radius,
            0.01
        );
        assert!(Arc::ptr_eq(
            arena.frame(first_frame).unwrap().source.as_ref().unwrap(),
            &source
        ));
        arena.close(first).unwrap();
        assert_eq!(
            arena.lensflare_source(second_frame).unwrap().0.glows[0].material,
            0
        );
    }
    #[test]
    fn lensflare_interrupted_material_load_blocks_replay_and_releases_prefix() {
        let directory =
            std::env::temp_dir().join(format!("lhr-lens-prefix-{}", std::process::id()));
        std::fs::create_dir_all(&directory).unwrap();
        let installation = lhr_assets::Installation::open(&directory).unwrap();
        let material = |texture: &str| lhr_assets::Material {
            flags: 0,
            ambient: [1.; 3],
            diffuse: [1.; 3],
            texture: texture.into(),
            emission: [0.; 3],
            opacity: 1.,
            alpha_texture: None,
            reflection: None,
            environment_texture: None,
            animation: None,
        };
        let mut flare = frame(1, None, [0.; 3]);
        flare.visual = Some(6);
        flare.render_flags = 0;
        flare.lensflare = Some(lhr_assets::LensflareRecord {
            glows: [0, 1]
                .map(|material| lhr_assets::LensflareGlowRecord {
                    position: 0.,
                    material,
                })
                .to_vec(),
        });
        let source = Arc::new(Model {
            materials: vec![material(""), material("missing.bmp")],
            frames: vec![flare],
        });
        let mut arena = ModelArena::default();
        let model = arena.create_model().unwrap();
        let key = arena
            .load_parsed_into_model(model, source.clone())
            .unwrap()
            .frames()[0];
        assert!(matches!(
            arena.load_plain_visual_resources(model, &installation),
            Err(ModelError::LoadedVisual(
                crate::loaded_visual_resources::LoadedVisualError::Asset(_)
            ))
        ));
        assert!(arena
            .loaded_visual_resources()
            .unwrap()
            .has_incomplete_admission());
        assert_eq!(
            arena
                .frame(key)
                .unwrap()
                .lensflare_materials
                .as_ref()
                .unwrap()
                .len(),
            1
        );
        assert!(matches!(
            arena.load_plain_visual_resources(model, &installation),
            Err(ModelError::LoadedVisual(
                crate::loaded_visual_resources::LoadedVisualError::IncompleteAdmission
            ))
        ));
        arena.close(model).unwrap();
        assert_eq!(
            arena
                .loaded_visual_resources()
                .unwrap()
                .lensflare_material_references(&source, 0),
            None
        );
        drop(installation);
        std::fs::remove_dir_all(directory).unwrap();
    }
    #[test]
    fn lensflare_forward_destructor_cursor_resumes_after_released_prefix() {
        let directory =
            std::env::temp_dir().join(format!("lhr-lens-destructor-{}", std::process::id()));
        std::fs::create_dir_all(&directory).unwrap();
        let installation = lhr_assets::Installation::open(&directory).unwrap();
        let material = lhr_assets::Material {
            flags: 0,
            ambient: [1.; 3],
            diffuse: [1.; 3],
            texture: String::new(),
            emission: [0.; 3],
            opacity: 1.,
            alpha_texture: None,
            reflection: None,
            environment_texture: None,
            animation: None,
        };
        let mut flare = frame(1, None, [0.; 3]);
        flare.visual = Some(6);
        flare.render_flags = 0;
        flare.lensflare = Some(lhr_assets::LensflareRecord {
            glows: [0, 1]
                .map(|material| lhr_assets::LensflareGlowRecord {
                    position: 0.,
                    material,
                })
                .to_vec(),
        });
        let source = Arc::new(Model {
            materials: vec![material.clone(), material],
            frames: vec![flare],
        });
        let mut arena = ModelArena::default();
        let model = arena.create_model().unwrap();
        let key = arena
            .load_parsed_into_model(model, source.clone())
            .unwrap()
            .frames()[0];
        arena
            .load_plain_visual_resources(model, &installation)
            .unwrap();
        let index = arena.frame_index(key).unwrap();
        let first = arena.frames[index].lensflare_materials.as_ref().unwrap()[0];
        arena
            .loaded_visual_resources_mut()
            .unwrap()
            .release_lensflare_glow_material(&source, 0, first)
            .unwrap();
        arena.frames[index].lensflare_release_cursor = 1;
        arena.close(model).unwrap();
        let owner = arena.loaded_visual_resources().unwrap();
        assert_eq!(owner.lensflare_material_references(&source, 0), None);
        assert_eq!(owner.lensflare_material_references(&source, 1), None);
        drop(installation);
        std::fs::remove_dir_all(directory).unwrap();
    }
    #[test]
    fn singlemesh_pose_failure_retains_object_but_cannot_replay_as_success() {
        let directory =
            std::env::temp_dir().join(format!("lhr-singlemesh-pose-prefix-{}", std::process::id()));
        std::fs::create_dir_all(&directory).unwrap();
        let installation = lhr_assets::Installation::open(&directory).unwrap();
        let mut visual = frame(1, None, [0.; 3]);
        visual.visual = Some(2);
        visual.render_flags = 0;
        visual.lods = vec![lhr_assets::Lod {
            distance: 0.,
            uv_only: None,
            vertices: [[0., 0., 0.], [1., 0., 0.], [0., 1., 0.]]
                .map(|position| lhr_assets::Vertex {
                    position,
                    normal: [0., 0., 1.],
                    uv: [0.; 2],
                })
                .to_vec(),
            groups: vec![lhr_assets::FaceGroup {
                material: lhr_assets::UNASSIGNED_MATERIAL,
                indices: vec![0, 1, 2],
            }],
        }];
        visual.skin = Some(lhr_assets::SkinRecord {
            lods: vec![lhr_assets::SkinLodRecord { definition: None }],
        });
        let source = Arc::new(Model {
            frames: vec![visual],
            materials: vec![],
        });
        let mut arena = ModelArena::default();
        let model = arena.create_model().unwrap();
        let key = arena
            .load_parsed_into_model(model, source)
            .unwrap()
            .frames()[0];
        assert_eq!(
            arena.load_plain_visual_resources(model, &installation),
            Err(ModelError::SkinPose(SkinPoseError::Source(
                "first skin definition unavailable"
            )))
        );
        assert!(arena.frame_object_resources(key).unwrap().is_some());
        assert!(arena
            .loaded_visual_resources()
            .unwrap()
            .has_incomplete_admission());
        assert_eq!(
            arena.load_plain_visual_resources(model, &installation),
            Err(ModelError::LoadedVisual(
                crate::loaded_visual_resources::LoadedVisualError::IncompleteAdmission
            ))
        );
        arena.close(model).unwrap();
        arena.reclaim_unused_visual_buffers().unwrap();
        assert_eq!(
            arena
                .loaded_visual_resources()
                .unwrap()
                .backend()
                .live_graphics(),
            0
        );
        drop(installation);
        std::fs::remove_dir_all(directory).unwrap();
    }
    #[test]
    fn shared_arena_load_close_keeps_external_survivors_and_other_models() {
        let source = Arc::new(Model {
            materials: vec![],
            frames: vec![frame(6, None, [1., 2., 3.])],
        });
        let mut arena = ModelArena::default();
        let scene = arena.construct_scene_owner_prefix().unwrap();
        let first = arena.create_model().unwrap();
        let second = arena.create_model().unwrap();
        arena.scene_add_frame(scene, first.root()).unwrap();
        arena.scene_add_frame(scene, second.root()).unwrap();
        let first_content = arena.load_parsed_into_model(first, source.clone()).unwrap();
        let second_content = arena
            .load_parsed_into_model(second, source.clone())
            .unwrap();
        let survivor = first_content.frames()[0];
        arena.retain(survivor).unwrap();
        arena.close(first).unwrap();
        assert_eq!(arena.frame(survivor).unwrap().owner, None);
        assert_eq!(arena.links(survivor).unwrap().parent, Some(first.root()));
        assert!(Arc::ptr_eq(
            arena.frame(survivor).unwrap().source.as_ref().unwrap(),
            &source
        ));
        assert_eq!(arena.model(second).unwrap().frames, second_content.frames());
        let reloaded = arena.load_parsed_into_model(first, source).unwrap();
        assert_ne!(reloaded.frames()[0], survivor);
        arena.release(survivor).unwrap();
        assert!(arena.frame(survivor).is_err());
        arena.close(first).unwrap();
        arena.close(second).unwrap();
        assert_eq!(
            arena.scene(scene).unwrap().frames(),
            &[first.root(), second.root()]
        );
    }
    #[test]
    fn shared_intake_failure_transfers_prefix_and_rejects_stale_or_foreign_resume() {
        let source = Arc::new(Model {
            materials: vec![],
            frames: vec![frame(6, None, [0.; 3]), frame(99, None, [0.; 3])],
        });
        let mut arena = ModelArena::default();
        let model = arena.create_model().unwrap();
        let mut failure = arena.load_parsed_into_model(model, source).unwrap_err();
        assert!(matches!(
            failure.error,
            ModelError::UnsupportedFrame { index: 1, .. }
        ));
        assert_eq!(failure.partial.transferred_frames(), 1);
        assert_eq!(
            arena.frame(failure.partial.frames()[0]).unwrap().references,
            1
        );
        let mut other = ModelArena::default();
        other.create_model().unwrap();
        assert_eq!(
            other.transfer_shared_model_content(&mut failure.partial),
            Err(ModelError::ForeignArena)
        );
        arena.close(model).unwrap();
        assert_eq!(
            arena.transfer_shared_model_content(&mut failure.partial),
            Err(ModelError::StaleParsedContent(model))
        );
    }
    #[test]
    fn model_prefix_uses_original_names_across_repeated_rename_and_reset() {
        let mut arena = ModelArena::default();
        let model = arena.create_model().unwrap();
        let content = arena
            .load_parsed_into_model(
                model,
                Arc::new(Model {
                    materials: vec![],
                    frames: vec![frame(6, None, [0.; 3])],
                }),
            )
            .unwrap();
        let key = content.frames()[0];
        arena.set_fast_find_enabled(true);
        arena.set_frame_name(model.root(), Some(b"taxi")).unwrap();
        arena.propagate_model_name(model).unwrap();
        assert_eq!(arena.frame(key).unwrap().name_bytes, b"taxi.fixture");
        assert_eq!(
            arena.original_name_pointer(key).unwrap(),
            crate::frame_fast_lookup::OriginalFrameName::Offset(5)
        );
        arena.set_frame_name(model.root(), Some(b"other")).unwrap();
        arena.propagate_model_name(model).unwrap();
        assert_eq!(arena.frame(key).unwrap().name_bytes, b"other.fixture");
        arena.set_frame_name(model.root(), None).unwrap();
        arena.propagate_model_name(model).unwrap();
        assert_eq!(arena.frame(key).unwrap().name_bytes, b"fixture");
        assert_eq!(
            arena.original_name_pointer(key).unwrap(),
            crate::frame_fast_lookup::OriginalFrameName::Offset(0)
        );
        arena.close(model).unwrap();
        assert_eq!(arena.fast_tree_root(), None);
    }
    #[test]
    fn filename_allocations_are_fresh_sharing_explicit_and_close_releases_last() {
        let mut arena = ModelArena::default();
        let a = arena.create_model().unwrap();
        let b = arena.create_model().unwrap();
        let c = arena.create_model().unwrap();
        arena.allocate_model_filename(a, b"models/car.4ds").unwrap();
        arena.allocate_model_filename(b, b"models/car.4ds").unwrap();
        let a_name = arena.model_filename(a).unwrap().unwrap();
        let b_name = arena.model_filename(b).unwrap().unwrap();
        assert_ne!(a_name, b_name);
        arena.copy_model_filename_reference(c, a).unwrap();
        assert_eq!(arena.filename(a_name).unwrap().references(), 2);
        arena.close(a).unwrap();
        assert_eq!(arena.filename(a_name).unwrap().references(), 1);
        arena.close(c).unwrap();
        assert!(arena.filename(a_name).is_err());
        assert_eq!(arena.filename(b_name).unwrap().references(), 1);
        let other = ModelArena::default();
        assert_eq!(
            other.filename(b_name).unwrap_err(),
            ModelError::ForeignArena
        );
    }
    #[test]
    fn vehicle_projection_reads_live_filename_ownership_and_rejects_stale_or_oversize() {
        use crate::vehicle_frame_backend::{
            VehicleFrameBackend, VehicleFrameError, VehicleFrameMemory,
        };
        use crate::vehicle_init::VehicleInitBackend;
        let mut arena = ModelArena::default();
        let a = arena.create_model().unwrap();
        let b = arena.create_model().unwrap();
        let c = arena.create_model().unwrap();
        let oversized = arena.create_model().unwrap();
        let raw_name = b"models\\car.i3d";
        arena.allocate_model_filename(a, raw_name).unwrap();
        arena.allocate_model_filename(b, raw_name).unwrap();
        arena.copy_model_filename_reference(c, a).unwrap();
        arena
            .allocate_model_filename(oversized, &vec![b'x'; 0x10000])
            .unwrap();
        let mut heap = VehicleFrameMemory::default();
        let mut backend = VehicleFrameBackend::new(&mut arena, &mut heap);
        let a_frame = backend.frame_address(a.root()).unwrap();
        let b_frame = backend.frame_address(b.root()).unwrap();
        let c_frame = backend.frame_address(c.root()).unwrap();
        let oversized_frame = backend.frame_address(oversized.root()).unwrap();
        let pointer = backend.read_word(a_frame + 0x154).unwrap();
        assert_ne!(pointer, backend.read_word(b_frame + 0x154).unwrap());
        assert_eq!(pointer, backend.read_word(c_frame + 0x154).unwrap());
        assert_eq!(backend.read_word(pointer - 4).unwrap(), 2);
        for (offset, expected) in raw_name.iter().copied().chain([0]).enumerate() {
            assert_eq!(
                backend.read_byte(pointer + offset as u32).unwrap(),
                expected
            );
        }
        let beyond = pointer + raw_name.len() as u32 + 1;
        assert_eq!(
            backend.read_byte(beyond),
            Err(VehicleFrameError::Address(beyond))
        );
        assert_eq!(
            backend.write_byte(pointer, b'X'),
            Err(VehicleFrameError::Address(pointer))
        );
        assert_eq!(
            backend.free(pointer),
            Err(VehicleFrameError::Address(pointer))
        );
        assert!(matches!(
            backend.read_word(oversized_frame + 0x154),
            Err(VehicleFrameError::Address(_))
        ));
        backend.arena_mut().close(a).unwrap();
        assert_eq!(backend.read_word(a_frame + 0x154).unwrap(), 0);
        assert_eq!(backend.read_word(pointer - 4).unwrap(), 1);
        backend.arena_mut().close(c).unwrap();
        assert!(matches!(
            backend.read_byte(pointer),
            Err(VehicleFrameError::Arena(ModelError::UnknownFilename(_)))
        ));
        backend
            .arena_mut()
            .allocate_model_filename(a, raw_name)
            .unwrap();
        assert_ne!(pointer, backend.read_word(a_frame + 0x154).unwrap());
        assert!(matches!(
            backend.read_byte(pointer),
            Err(VehicleFrameError::Arena(ModelError::UnknownFilename(_)))
        ));
    }
    #[test]
    fn original_static_path_rewrites_and_preserves_the_native_extension_rejection() {
        assert_eq!(
            original_static_geometry_path(b"models/example.i3d").unwrap(),
            "models/example.4ds"
        );
        assert_eq!(
            original_static_geometry_path(b"ab.other").unwrap(),
            "ab.4ds"
        );
        for name in [
            b"a.i3d".as_slice(),
            b".i3d",
            b"ab.4ds",
            b"ab.4DS",
            b"no_extension",
            b"",
        ] {
            assert_eq!(
                original_static_geometry_path(name),
                Err(ModelError::NativeModelOpenResult(0x80000007))
            );
        }
        let mut name = b"ab.".to_vec();
        name.extend(std::iter::repeat_n(b'x', 300));
        assert_eq!(original_static_geometry_path(&name).unwrap(), "ab.4ds");
        let mut name = vec![b'x'; 267];
        name.extend_from_slice(b".z");
        assert!(matches!(
            original_static_geometry_path(&name),
            Err(ModelError::OriginalModelOpenUnavailable(_))
        ));
    }
    #[test]
    fn installation_reopen_reads_real_file_closes_before_lookup_and_retains_root() {
        let path = std::env::temp_dir().join(format!(
            "lhr-shared-model-{}-{}",
            std::process::id(),
            crate::frame_lookup::incarnation()
        ));
        std::fs::create_dir(&path).unwrap();
        let mut bytes = b"4DS\0".to_vec();
        bytes.extend(29u16.to_le_bytes());
        bytes.extend([0; 8]);
        bytes.extend([0; 5]);
        std::fs::write(path.join("fixture.4ds"), &bytes).unwrap();
        std::fs::create_dir(path.join("models")).unwrap();
        std::fs::write(path.join("models/fixture.4ds"), &bytes).unwrap();
        let installation = lhr_assets::Installation::open(&path).unwrap();
        let mut arena = ModelArena::default();
        let model = arena.create_model().unwrap();
        arena
            .reopen_model_asset(model, &installation, "fixture.4ds")
            .unwrap();
        let filename = arena.model_filename(model).unwrap().unwrap();
        assert_eq!(arena.filename(filename).unwrap().bytes(), b"fixture.4ds");
        arena.set_frame_name(model.root(), Some(b"placed")).unwrap();
        arena.set_fast_find_enabled(true);
        arena
            .open_original_static_model(model, &installation, "fixture.i3d")
            .unwrap();
        assert!(arena.fast_tree.enabled);
        assert!(arena.filename(filename).is_err());
        let original_filename = arena.model_filename(model).unwrap().unwrap();
        assert_eq!(
            arena.filename(original_filename).unwrap().bytes(),
            b"fixture.i3d"
        );
        arena
            .open_original_static_model(model, &installation, "models\\fixture.i3d")
            .unwrap();
        assert!(arena.filename(original_filename).is_err());
        let original_filename = arena.model_filename(model).unwrap().unwrap();
        assert_eq!(
            arena.filename(original_filename).unwrap().bytes(),
            b"models\\fixture.i3d"
        );
        let rejected = arena
            .open_original_static_model(model, &installation, "fixture.4ds")
            .unwrap_err();
        assert_eq!(
            rejected.error,
            ModelError::NativeModelOpenResult(0x80000007)
        );
        assert!(arena.filename(original_filename).is_err());
        assert!(arena.fast_tree.enabled);

        let failure = arena
            .reopen_model_asset(model, &installation, "missing.4ds")
            .unwrap_err();
        assert!(matches!(failure.error, ModelError::Asset(_)));
        assert_eq!(arena.model_filename(model).unwrap(), None);
        assert!(arena.filename(filename).is_err());
        assert_eq!(arena.model(model).unwrap().key, model);
        std::fs::remove_dir_all(path).unwrap();
    }
    #[test]
    fn materializes_owned_hierarchy_and_original_bytes() {
        let mut parent = frame(6, None, [10., 0., 0.]);
        parent.scale = [2.; 3];
        parent.dummy_bounds.as_mut().unwrap()[0][0] = f32::from_bits(0x7fc01234);
        let source = Arc::new(Model {
            materials: Vec::new(),
            frames: vec![parent, frame(1, Some(0), [1., 2., 3.])],
        });
        let mut loaded = MaterializedModel::from_parsed(source.clone()).unwrap();
        assert!(Arc::ptr_eq(&source, loaded.source()));
        assert!(loaded.is_complete());
        let keys = loaded.source_frame_keys().to_vec();
        let matrices = loaded.world_matrices().unwrap();
        assert_eq!(&matrices[1].elements[12..15], &[12., 4., 6.]);
        assert_eq!(
            loaded.arena.graph.links(keys[0]).unwrap().parent,
            Some(loaded.root())
        );
        assert_eq!(
            loaded.arena.graph.links(keys[1]).unwrap().parent,
            Some(keys[0])
        );
        for &key in &keys {
            let f = loaded.arena.frame(key).unwrap();
            assert_eq!(f.references, 1);
            assert_eq!(f.owner, Some(loaded.root.into()));
            assert_eq!(f.properties, [0xff, 0, 0x80]);
        }
        assert_eq!(
            loaded.arena.frame(keys[0]).unwrap().dummy_bounds.unwrap()[0][0].to_bits(),
            0x7fc01234
        );
        assert!(loaded.storage_bytes().unwrap() > 0);
    }
    #[test]
    fn model_ctor_rva_0x33410_sets_null_filename_null_controller_model_kind() {
        // PC RVA 0x33410 (VA 0x10033410; REA formed Ghidra body FUN_10033410,
        // ev_2f374fe7...; mafia-re I3d_model.cpp:14-21): the three derived
        // words are file_name NULL, ipol_set NULL and m_Type FRAME_MODEL on
        // top of the base-frame projection.
        let mut arena = ModelArena::default();
        let model = arena.create_model().unwrap();
        let mi = arena.model_index(model).unwrap();
        assert!(arena.models[mi].filename.is_none());
        assert!(arena.models[mi].original_ipol_set.is_none());
        assert_eq!(
            arena.state(model.root()).unwrap().kind,
            crate::frame_transform::FrameKind::Model
        );
        // Base projection words ride along: identity matrices, unit scale,
        // identity rotation, ctor flags and empty name stores.
        let state = arena.state(model.root()).unwrap();
        assert_eq!(state.scale, [1., 1., 1.]);
        assert_eq!(state.flags, 0x4000003d);
        arena.release(model.root()).unwrap();
        assert_eq!(arena.live_frame_count(), 0);
    }
    #[test]
    fn model_add_delete_frame_rvas_0x33680_0x33720_order_and_residue() {
        // PC RVAs 0x33680/0x33720 (VAs 0x10033680/0x10033720; REA formed
        // Ghidra bodies FUN_10033680/FUN_10033720; mafia-re
        // I3d_model.cpp:80-104): AddFrame retains first, then deletes from
        // the previous owner, pushes and stores the owner; DeleteFrame
        // swap-removes, nulls the owner and releases on a positive count.
        // A miss maps to FrameNotOwned (native OBJECTNOTFOUND, disclosed).
        let mut arena = ModelArena::default();
        let model = arena.create_model().unwrap();
        let member = arena.create_dummy_frame().unwrap();
        assert_eq!(arena.frame(member).unwrap().references, 1);
        arena.add_frame(model, member).unwrap();
        assert_eq!(arena.frame(member).unwrap().references, 2);
        assert_eq!(arena.frame_owner_of(member).unwrap(), Some(model.into()));
        arena.delete_frame(model, member).unwrap();
        assert_eq!(arena.frame(member).unwrap().references, 1);
        assert_eq!(arena.frame_owner_of(member).unwrap(), None);
        assert!(matches!(
            arena.delete_frame(model, member),
            Err(ModelError::FrameNotOwned { .. })
        ));
        arena.release(member).unwrap();
        arena.release(model.root()).unwrap();
        assert_eq!(arena.live_frame_count(), 0);
    }
    #[test]
    fn working_name_owner_fastfind_lastdestroyed_readers() {
        // Working names, no LS3DF FUNCTION addresses: m_pOwner at +0x10c
        // (delete path only, RVA 0x1ab00), renderState[RS_FAST_FIND] (name
        // verbs only) and the lastDestroyedFrame global (dtor/Enum guards).
        let mut arena = ModelArena::default();
        assert!(!arena.fast_find_enabled());
        arena.set_fast_find_enabled(true);
        assert!(arena.fast_find_enabled());
        assert_eq!(arena.last_destroyed_frame(), None);
        let model = arena.create_model().unwrap();
        let member = arena.create_dummy_frame().unwrap();
        assert_eq!(arena.frame_owner_of(member).unwrap(), None);
        arena.add_frame(model, member).unwrap();
        assert_eq!(arena.frame_owner_of(member).unwrap(), Some(model.into()));
        assert!(arena
            .frame_owner_of(crate::frame_transform::FrameKey(u32::MAX))
            .is_err());
        let temp = arena.create_dummy_frame().unwrap();
        arena.release(temp).unwrap();
        assert_eq!(arena.last_destroyed_frame(), Some(temp));
        arena.release(member).unwrap();
        arena.release(model.root()).unwrap();
        assert_eq!(arena.live_frame_count(), 0);
    }
    #[test]
    fn materializes_joint_hierarchy_without_inventing_binding_or_cache_values() {
        let mut first = frame(10, None, [10., 0., 0.]);
        first.scale = [2.; 3];
        let mut bone_matrix = SMatrix::identity().elements;
        bone_matrix[2] = f32::from_bits(0x7fc01234);
        bone_matrix[12] = -0.;
        first.joint = Some(lhr_assets::JointRecord {
            bone_matrix,
            index: u32::MAX,
        });
        let mut second = frame(10, Some(0), [1., 2., 3.]);
        second.joint = first.joint.clone();
        let source = Arc::new(Model {
            materials: Vec::new(),
            frames: vec![first, second, frame(1, Some(1), [1., 0., 0.])],
        });
        let mut loaded = MaterializedModel::from_parsed(source).unwrap();
        assert!(loaded.is_complete());
        let keys = loaded.source_frame_keys().to_vec();
        let matrices = loaded.world_matrices().unwrap();
        assert_eq!(&matrices[1].elements[12..15], &[12., 4., 6.]);
        assert_eq!(&matrices[2].elements[12..15], &[14., 4., 6.]);
        for &key in &keys[..2] {
            let joint = loaded.arena.joint_state(key).unwrap();
            assert_eq!(joint.bone_matrix.elements[2].to_bits(), 0x7fc01234);
            assert_eq!(joint.bone_matrix.elements[12].to_bits(), 0x80000000);
            assert_eq!(joint.matrix_184.elements[0].to_bits(), 0x3c23d70a);
            assert_eq!(joint.index, u32::MAX);
            assert_eq!(joint.flags, 1);
            assert_eq!(joint.joint_matrix, None);
            assert_eq!(joint.singlemesh, None);
            assert_eq!(loaded.arena.frame(key).unwrap().references, 1);
            assert_eq!(
                loaded.arena.frame(key).unwrap().owner,
                Some(loaded.root.into())
            );
        }
    }

    #[test]
    fn materializes_light_raw_load_image_without_running_setters() {
        let mut source_light = frame(2, Some(0), [4., 5., 6.]);
        source_light.light = Some(lhr_assets::LightRecord {
            mode: 0x87654321,
            light_type: 1,
            power: -0.,
            diffuse: [0.25, 0.5, f32::from_bits(0x7fc01234)],
            range: [12., 45.],
            cone: [0.2, 0.8],
        });
        let source = Arc::new(Model {
            materials: vec![],
            frames: vec![frame(6, None, [1., 2., 3.]), source_light],
        });
        let mut loaded = MaterializedModel::from_parsed(source).unwrap();
        let keys = loaded.source_frame_keys().to_vec();
        let key = keys[1];
        assert_eq!(loaded.arena.links(key).unwrap().parent, Some(keys[0]));
        assert_eq!(loaded.arena.frame(key).unwrap().source_index, Some(1));
        assert_eq!(loaded.arena.frame(key).unwrap().properties, [0xff, 0, 0x80]);
        let light = loaded.arena.light(key).unwrap();
        assert_eq!(light.mode, 0x87654321);
        assert_eq!(light.light_type, 1);
        assert_eq!(light.intensity.to_bits(), 0x80000000);
        assert_eq!(light.color[2].to_bits(), 0x7fc01234);
        assert_eq!(light.range, [12., 45.]);
        assert_eq!(light.cone, [0.2, 0.8]);
        // Native LoadImage leaves the constructor's derived caches intact.
        assert_eq!(light.scaled_color, [1.; 3]);
        // Ownership transfer links the model and performs the normal Update.
        assert_eq!((light.near_scaled, light.far_scaled), (12., 45.));
        assert_eq!(loaded.arena.light_random_state().state(), 2745024);
        loaded.close().unwrap();
        assert!(loaded.arena.light(key).is_err());
    }
    #[test]
    fn missing_light_record_does_not_materialize_an_invented_light() {
        let source = Arc::new(Model {
            materials: vec![],
            frames: vec![frame(2, None, [0.; 3])],
        });
        let failure = MaterializedModel::from_parsed(source).unwrap_err();
        assert!(matches!(failure.error, ModelError::MissingLightRecord(0)));
    }
    #[test]
    fn missing_joint_payload_preserves_prefix_and_never_claims_complete() {
        let source = Arc::new(Model {
            materials: Vec::new(),
            frames: vec![frame(6, None, [0.; 3]), frame(10, Some(0), [0.; 3])],
        });
        let failure = MaterializedModel::from_parsed(source).unwrap_err();
        assert_eq!(failure.error, ModelError::MissingJointRecord(1));
        assert!(!failure.partial.is_complete());
        assert_eq!(failure.partial.source_frame_keys().len(), 1);
        let key = failure.partial.source_frame_keys()[0];
        assert_eq!(
            failure.partial.arena.frame(key).unwrap().owner,
            Some(failure.partial.root.into())
        );
        assert_eq!(failure.partial.arena.frame(key).unwrap().references, 1);
    }

    fn two_lod_skinned_source(bad_second_partition: bool) -> Arc<Model> {
        let mut source = (*skinned_source()).clone();
        let visual = &mut source.frames[0];
        let mut second = visual.lods[0].clone();
        second.vertices[0].position = [2., 4., 6.];
        second.vertices.push(lhr_assets::Vertex {
            position: [12., 13., 14.],
            normal: [0., 0., 1.],
            uv: [0., 0.],
        });
        visual.lods.push(second);
        let mut definition = visual.skin.as_ref().unwrap().lods[0]
            .definition
            .as_ref()
            .unwrap()
            .clone();
        definition.root_vertex_count = if bad_second_partition { 0 } else { 2 };
        visual
            .skin
            .as_mut()
            .unwrap()
            .lods
            .push(lhr_assets::SkinLodRecord {
                definition: Some(definition),
            });
        Arc::new(source)
    }

    #[test]
    fn selected_singlemesh_lod_uses_its_own_definition_and_joint_invalidation() {
        let directory = std::env::temp_dir().join(format!(
            "lhr-selected-skin-lod-{}-{}",
            std::process::id(),
            crate::frame_lookup::incarnation()
        ));
        std::fs::create_dir_all(&directory).unwrap();
        let installation = lhr_assets::Installation::open(&directory).unwrap();
        let mut arena = ModelArena::default();
        let model = arena.create_model().unwrap();
        arena
            .load_parsed_into_model(model, two_lod_skinned_source(false))
            .unwrap();
        arena
            .load_plain_visual_resources(model, &installation)
            .unwrap();
        let visual = arena.model(model).unwrap().frames[0];
        let joint = arena.model(model).unwrap().frames[1];
        arena
            .prepare_owned_selected_singlemesh_lod(visual, 1)
            .unwrap();
        assert_eq!(
            arena
                .owned_singlemesh_selected_vertices(visual, 0)
                .unwrap()
                .len(),
            2
        );
        let before = arena.owned_singlemesh_selected_vertices(visual, 1).unwrap();
        assert_eq!(before.len(), 3);
        let before = before[0].position;
        assert_eq!(
            arena
                .owned_singlemesh_selected_vertices(visual, 0)
                .unwrap()
                .len(),
            2
        );
        arena.graph.assign_position(joint, [9., 0., 0.]).unwrap();
        arena.update_frame(model.root()).unwrap();
        arena
            .prepare_owned_selected_singlemesh_lod(visual, 1)
            .unwrap();
        let after = arena.owned_singlemesh_selected_vertices(visual, 1).unwrap();
        assert_eq!(after.len(), 3);
        assert_ne!(before, after[0].position);
        assert_eq!(
            arena
                .owned_singlemesh_selected_vertices(visual, 0)
                .unwrap()
                .len(),
            2
        );
        arena.close(model).unwrap();
        std::fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn selected_singlemesh_lod_error_keeps_owned_prefix_and_terminal_retry() {
        let directory = std::env::temp_dir().join(format!(
            "lhr-selected-skin-error-{}-{}",
            std::process::id(),
            crate::frame_lookup::incarnation()
        ));
        std::fs::create_dir_all(&directory).unwrap();
        let installation = lhr_assets::Installation::open(&directory).unwrap();
        let mut arena = ModelArena::default();
        let model = arena.create_model().unwrap();
        arena
            .load_parsed_into_model(model, two_lod_skinned_source(true))
            .unwrap();
        arena
            .load_plain_visual_resources(model, &installation)
            .unwrap();
        let visual = arena.model(model).unwrap().frames[0];
        let expected = ModelError::SkinPose(SkinPoseError::Deformation(
            crate::singlemesh_deformation::DeformationUnavailable::VertexCount,
        ));
        assert_eq!(
            arena.prepare_owned_selected_singlemesh_lod(visual, 1),
            Err(expected.clone())
        );
        assert!(arena.frame_object_resources(visual).unwrap().is_some());
        assert_eq!(
            arena.prepare_owned_selected_singlemesh_lod(visual, 1),
            Err(expected.clone())
        );
        assert_eq!(
            arena.owned_singlemesh_selected_vertices(visual, 0),
            Err(expected)
        );
        arena.close(model).unwrap();
        std::fs::remove_dir_all(directory).unwrap();
    }

    pub(crate) fn skinned_source() -> Arc<Model> {
        let mut mesh = frame(1, None, [0.; 3]);
        mesh.visual = Some(2);
        mesh.render_flags = 0;
        mesh.lods.push(lhr_assets::Lod {
            distance: 0.,
            uv_only: None,
            vertices: vec![
                lhr_assets::Vertex {
                    position: [1., 2., 3.],
                    normal: [0., 1., 0.],
                    uv: [0.25, 0.75],
                },
                lhr_assets::Vertex {
                    position: [9.; 3],
                    normal: [-0., 0., 1.],
                    uv: [1.; 2],
                },
            ],
            groups: vec![],
        });
        let bone = lhr_assets::SkinBoneRecord {
            matrix: SMatrix::identity().elements,
            rigid_vertex_count: 0,
            weighted_vertex_count: 1,
            blend_joint_index: 2,
            bounds: [-1., -1., -1., 1., 1., 1.],
            weights: vec![0.25],
        };
        let mut unused = bone.clone();
        unused.weighted_vertex_count = 0;
        unused.weights.clear();
        mesh.skin = Some(lhr_assets::SkinRecord {
            lods: vec![lhr_assets::SkinLodRecord {
                definition: Some(lhr_assets::SkinLodDefinition {
                    root_vertex_count: 1,
                    bounds: [-1., -1., -1., 1., 1., 1.],
                    bones: vec![bone, unused],
                }),
            }],
        });
        let mut a = frame(10, Some(0), [4., 0., 0.]);
        a.joint = Some(lhr_assets::JointRecord {
            bone_matrix: SMatrix::identity().elements,
            index: 0,
        });
        let mut b = frame(10, Some(0), [0., 8., 0.]);
        b.joint = Some(lhr_assets::JointRecord {
            bone_matrix: SMatrix::identity().elements,
            index: 1,
        });
        Arc::new(Model {
            materials: vec![],
            frames: vec![mesh, a, b],
        })
    }

    fn synthetic_joint_animation() -> Arc<lhr_assets::animation::AnimationSet> {
        let mut payload = vec![1, 0, 10, 0];
        payload.extend(12u32.to_le_bytes());
        payload.extend(17u32.to_le_bytes());
        payload.extend(b"bone\0");
        payload.extend(6u16.to_le_bytes());
        payload.extend(0u16.to_le_bytes());
        for values in [
            vec![1., 0., 0., 0., 1., 0.001, 0., 0.],
            vec![4., 0., 0., 8., 2., 0.],
        ] {
            payload.extend(2u16.to_le_bytes());
            payload.extend(0u16.to_le_bytes());
            payload.extend(10u16.to_le_bytes());
            payload.extend(0u16.to_le_bytes());
            for value in values {
                payload.extend(f32::to_le_bytes(value));
            }
        }
        let mut bytes = b"5DS\0".to_vec();
        bytes.extend(20u16.to_le_bytes());
        bytes.extend([0; 8]);
        bytes.extend((payload.len() as u32).to_le_bytes());
        bytes.extend(payload);
        Arc::new(lhr_assets::animation::parse_5ds(&bytes).unwrap())
    }

    #[test]
    fn successful_owned_animation_tick_preserves_prior_terminal_skin_error() {
        use crate::animation_controller::LiveAnimationResource;
        use crate::model_animation_runtime::{
            ModelAnimationDestination, ModelControllerAllocation, ModelControllerAllocationFailure,
            ModelControllerFactory,
        };
        struct Factory;
        impl ModelControllerFactory for Factory {
            type Error = std::convert::Infallible;
            fn allocate(
                &mut self,
                owner: ModelAnimationDestination,
            ) -> Result<Option<ModelControllerAllocation>, Self::Error> {
                Ok(Some(ModelControllerAllocation::new(owner, false)))
            }
            fn allocation_failed(
                &mut self,
                _: ModelControllerAllocationFailure,
            ) -> Result<(), Self::Error> {
                unreachable!("allocated fixture")
            }
        }
        let directory = std::env::temp_dir().join(format!(
            "lhr-owned-tick-prior-error-{}-{}",
            std::process::id(),
            crate::frame_lookup::incarnation()
        ));
        std::fs::create_dir_all(&directory).unwrap();
        let installation = lhr_assets::Installation::open(&directory).unwrap();
        let mut source = skinned_source();
        let joint = &mut Arc::make_mut(&mut source).frames[1];
        joint.name = "bone".into();
        joint.name_bytes = b"bone".to_vec();
        let mut arena = ModelArena::default();
        let model = arena.create_model().unwrap();
        let content = arena.load_parsed_into_model(model, source).unwrap();
        arena
            .load_plain_visual_resources(model, &installation)
            .unwrap();
        let mi = arena.model_index(model).unwrap();
        let prior = SkinPoseError::Source("prior interrupted lazy pose");
        arena.models[mi].skin_pose_error = Some(prior.clone());
        let resource = LiveAnimationResource::new(synthetic_joint_animation(), 2).unwrap();
        arena
            .set_original_model_animation(model, Some(&resource), 0, 1., 0, &mut Factory)
            .unwrap();
        assert!(arena.tick_original_model_animation(model, 0).unwrap());
        assert!(arena.tick_original_model_animation(model, 40).unwrap());
        assert_eq!(arena.models[mi].skin_pose_error, Some(prior.clone()));
        assert_eq!(
            arena.owned_singlemesh_lod0_vertices(content.frames()[0], 0),
            Err(ModelError::SkinPose(prior))
        );
        arena.publish_runtime_buffers().unwrap();
        arena.close(model).unwrap();
        std::fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn skeletal_sample_updates_owned_joint_and_invalidates_old_skin_pose() {
        let mut source = skinned_source();
        let joint = &mut Arc::make_mut(&mut source).frames[1];
        joint.name = "bone".into();
        joint.name_bytes = b"bone".to_vec();
        let mut loaded = MaterializedModel::from_parsed(source.clone()).unwrap();
        loaded.prepare_skin_pose().unwrap();
        let old_position = loaded.skin_pose().unwrap().vertices(0).unwrap()[0].position;
        let animation = crate::skeletal_animation::SkeletalAnimation::new(
            &source,
            synthetic_joint_animation(),
            loaded.source_frame_keys(),
        )
        .unwrap();
        let sampled = animation.sample(200).unwrap();
        loaded.evaluate_skeletal_animation(&animation, 200).unwrap();
        assert!(loaded.skin_pose().is_none());
        let joint = loaded.arena.state(loaded.source_frame_keys()[1]).unwrap();
        assert_eq!(joint.local.elements[12..15], sampled[0].position.unwrap());
        assert_eq!(
            joint.rotation.wxyz.map(f32::to_bits),
            sampled[0].rotation.unwrap().wxyz.map(f32::to_bits)
        );
        loaded.prepare_skin_pose().unwrap();
        assert_ne!(
            loaded.skin_pose().unwrap().vertices(0).unwrap()[0].position,
            old_position
        );
        let before = *loaded.arena.state(loaded.source_frame_keys()[1]).unwrap();
        assert!(loaded.evaluate_skeletal_animation(&animation, 401).is_err());
        assert_eq!(
            *loaded.arena.state(loaded.source_frame_keys()[1]).unwrap(),
            before
        );
        assert!(loaded.skin_pose().is_some());
        let other_source = Arc::new(source.as_ref().clone());
        let other = crate::skeletal_animation::SkeletalAnimation::new(
            &other_source,
            synthetic_joint_animation(),
            loaded.source_frame_keys(),
        )
        .unwrap();
        assert_eq!(
            loaded.evaluate_skeletal_animation(&other, 200),
            Err(ModelError::AnimationIdentity)
        );
    }

    #[test]
    fn parsed_target_references_keep_membership_and_reject_missing_payload() {
        let mut target = frame(7, None, [1., 0., 0.]);
        target.target = Some(lhr_assets::TargetRecord {
            flags: 0,
            frame_indices: vec![0, 1, 1],
        });
        let source = Arc::new(Model {
            materials: vec![],
            frames: vec![frame(6, None, [0.; 3]), target],
        });
        let loaded = MaterializedModel::from_parsed(source).unwrap();
        let keys = loaded.source_frame_keys();
        assert_eq!(
            loaded.arena.graph.target_state(keys[1]).unwrap().frames(),
            &[keys[0], keys[0]]
        );
        assert_ne!(loaded.arena.state(keys[0]).unwrap().flags & 0x4000, 0);
        let missing = Arc::new(Model {
            materials: vec![],
            frames: vec![frame(7, None, [0.; 3])],
        });
        assert_eq!(
            MaterializedModel::from_parsed(missing).unwrap_err().error,
            ModelError::MissingTargetRecord(0)
        );
    }

    #[test]
    fn skin_pose_binds_original_indices_blends_and_preserves_source_and_suffix() {
        let source = skinned_source();
        let mut loaded = MaterializedModel::from_parsed(source.clone()).unwrap();
        assert!(loaded.skin_pose().is_none());
        loaded.prepare_skin_pose().unwrap();
        let pose = loaded.skin_pose().unwrap().vertices(0).unwrap();
        assert_eq!(pose[0].position, [2., 8., 3.]);
        assert_eq!(pose[0].normal, [0., 1., 0.]);
        assert_eq!(pose[1].position, [9.; 3]);
        assert_eq!(pose[1].normal[0].to_bits(), (-0.0_f32).to_bits());
        assert_eq!(source.frames[0].lods[0].vertices[0].position, [1., 2., 3.]);
        assert_eq!(source.frames[0].lods[0].vertices[0].uv, [0.25, 0.75]);
        let target = loaded.source_frame_keys()[0];
        let bounds = loaded.arena.singlemesh_bound_volume(target).unwrap();
        assert_eq!(bounds.bbox.min, [-1.; 3]);
        assert_eq!(bounds.bbox.max, [5., 9., 1.]);
        assert_eq!(bounds.center, [2., 4., 0.]);
        assert_eq!(bounds.radius.to_bits(), 35_f32.sqrt().to_bits());
        assert_eq!(
            loaded
                .arena
                .joint_state(loaded.source_frame_keys()[1])
                .unwrap()
                .singlemesh,
            Some(target)
        );
        assert!(loaded.skin_pose().unwrap().vertices(1).is_none());
        loaded.prepare_skin_pose().unwrap();
        assert_eq!(
            loaded.skin_pose().unwrap().vertices(0).unwrap()[0].position,
            [2., 8., 3.]
        );
        assert_eq!(
            loaded.arena.singlemesh_bound_volume(target).unwrap(),
            bounds
        );
    }

    #[test]
    fn skin_pose_never_publishes_missing_joint_or_malformed_partition_fallback() {
        let mut source = skinned_source();
        Arc::make_mut(&mut source).frames[2]
            .joint
            .as_mut()
            .unwrap()
            .index = 2;
        let mut loaded = MaterializedModel::from_parsed(source).unwrap();
        assert!(loaded.prepare_skin_pose().is_err());
        assert!(loaded.skin_pose().is_none());
        let mut source = skinned_source();
        Arc::make_mut(&mut source).frames[0]
            .skin
            .as_mut()
            .unwrap()
            .lods[0]
            .definition
            .as_mut()
            .unwrap()
            .root_vertex_count = 0;
        let mut loaded = MaterializedModel::from_parsed(source).unwrap();
        assert!(loaded.prepare_skin_pose().is_err());
        assert!(loaded.skin_pose().is_none());
    }
    #[test]
    fn unsupported_frame_preserves_loaded_prefix_ownership() {
        let source = Arc::new(Model {
            materials: Vec::new(),
            frames: vec![frame(6, None, [0.; 3]), frame(0xfe, None, [0.; 3])],
        });
        let failure = MaterializedModel::from_parsed(source).unwrap_err();
        assert_eq!(
            failure.error,
            ModelError::UnsupportedFrame {
                index: 1,
                kind: 0xfe,
                visual: None
            }
        );
        let partial = failure.partial;
        assert!(!partial.is_complete());
        assert_eq!(partial.source_frame_keys().len(), 1);
        let key = partial.source_frame_keys()[0];
        assert_eq!(
            partial.arena.frame(key).unwrap().owner,
            Some(partial.root.into())
        );
        assert_eq!(partial.arena.frame(key).unwrap().references, 1);
        assert_eq!(
            partial.arena.graph.links(key).unwrap().parent,
            Some(partial.root())
        );
        assert_eq!(partial.arena.state(partial.root()).unwrap().update_count, 0);
    }
    #[test]
    fn transfers_last_owner_then_destroys_supported_unreferenced_frame() {
        let source = Arc::new(Model {
            materials: Vec::new(),
            frames: vec![frame(6, None, [0.; 3]), frame(1, None, [0.; 3])],
        });
        let mut loaded = MaterializedModel::from_parsed(source).unwrap();
        let key = loaded.source_frame_keys()[0];
        let next = loaded.arena.create_model().unwrap();
        loaded.arena.add_frame(next, key).unwrap();
        assert_eq!(
            loaded.arena.model(loaded.root).unwrap().frames,
            [loaded.source_frame_keys()[1]]
        );
        assert_eq!(loaded.arena.frame(key).unwrap().owner, Some(next.into()));
        assert_eq!(loaded.arena.frame(key).unwrap().references, 1);
        loaded.arena.close(next).unwrap();
        assert!(
            matches!(loaded.arena.frame(key), Err(ModelError::UnknownFrame(dead)) if dead == key)
        );
        assert!(
            matches!(loaded.arena.state(key), Err(ModelError::UnknownFrame(dead)) if dead == key)
        );
    }
    #[test]
    fn persistent_root_reopens_with_new_keys_and_preserves_external_source_backing() {
        let source = Arc::new(Model {
            materials: Vec::new(),
            frames: vec![frame(6, None, [3., 0., 0.])],
        });
        let old_source = Arc::downgrade(&source);
        let mut loaded = MaterializedModel::from_parsed(source).unwrap();
        let root = loaded.root();
        let old_identity = Arc::clone(loaded.identity());
        let old = loaded.source_frame_keys()[0];
        loaded.arena.retain(old).unwrap();
        loaded.close().unwrap();
        assert!(!loaded.is_complete());
        assert!(!Arc::ptr_eq(&old_identity, loaded.identity()));
        assert_eq!(loaded.arena.frame(old).unwrap().references, 1);
        assert_eq!(loaded.arena.frame(old).unwrap().owner, None);
        assert_eq!(loaded.arena.links(old).unwrap().parent, Some(root));
        let replacement = Arc::new(Model {
            materials: Vec::new(),
            frames: vec![frame(6, None, [7., 0., 0.])],
        });
        loaded.reopen_from_parsed(replacement).unwrap();
        assert!(loaded.is_complete());
        assert_eq!(loaded.root(), root);
        assert!(loaded.source_frame_keys()[0].0 > old.0);
        assert_eq!(loaded.arena.links(root).unwrap().child_count, 2);
        assert!(old_source.upgrade().is_some());
        loaded.arena.release(old).unwrap();
        assert!(old_source.upgrade().is_none());
        assert!(matches!(
            loaded.arena.retain(old),
            Err(ModelError::UnknownFrame(_))
        ));
        loaded.close().unwrap();
        loaded.close().unwrap();
        assert_eq!(loaded.arena.links(root).unwrap().child_count, 0);
    }

    #[test]
    fn failed_close_retains_prefix_and_can_resume_without_double_release() {
        let source = Arc::new(Model {
            materials: Vec::new(),
            frames: vec![frame(6, None, [0.; 3]), frame(1, None, [0.; 3])],
        });
        let mut loaded = MaterializedModel::from_parsed(source).unwrap();
        let keys = loaded.source_frame_keys().to_vec();
        assert_eq!(
            loaded.close(),
            Err(ModelError::Frame(FrameError::UnsupportedDestruction(
                keys[1]
            )))
        );
        assert!(!loaded.is_complete());
        assert!(matches!(
            loaded.arena.frame(keys[0]),
            Err(ModelError::UnknownFrame(_))
        ));
        assert_eq!(loaded.arena.frame(keys[1]).unwrap().references, 1);
        assert_eq!(
            loaded.arena.frame(keys[1]).unwrap().owner,
            Some(loaded.root.into())
        );
        assert_eq!(
            loaded.close(),
            Err(ModelError::Frame(FrameError::UnsupportedDestruction(
                keys[1]
            )))
        );
        let other = loaded.arena.create_model().unwrap();
        assert_eq!(
            loaded.arena.add_frame(other, keys[1]),
            Err(ModelError::CloseIncomplete(loaded.root))
        );
        loaded.arena.retain(keys[1]).unwrap();
        loaded.close().unwrap();
        assert_eq!(loaded.arena.frame(keys[1]).unwrap().references, 1);
        assert_eq!(loaded.arena.frame(keys[1]).unwrap().owner, None);
        assert!(loaded.source_frame_keys().is_empty());
    }
    #[test]
    fn interrupted_visual_load_closes_only_its_entered_empty_constructor() {
        let source = Arc::new(Model {
            materials: vec![],
            frames: vec![frame(1, None, [0.; 3])],
        });
        let mut loaded = MaterializedModel::from_parsed(source).unwrap();
        let visual = loaded.source_frame_keys()[0];
        assert_eq!(
            loaded.close(),
            Err(ModelError::Frame(FrameError::UnsupportedDestruction(
                visual
            )))
        );
        let fi = loaded.arena.frame_index(visual).unwrap();
        loaded.arena.frames[fi].visual_admission_attempted = true;
        assert!(loaded.arena.frames[fi].object_resources.is_none());
        loaded.close().unwrap();
        assert!(loaded.arena.frame(visual).is_err());
    }
    #[test]
    fn post_constructor_visual_failure_keeps_real_object_until_ordered_close() {
        let directory = std::env::temp_dir().join(format!(
            "lhr-visual-post-constructor-{}",
            std::process::id()
        ));
        std::fs::create_dir_all(&directory).unwrap();
        let installation = lhr_assets::Installation::open(&directory).unwrap();
        let source = Arc::new(Model {
            materials: vec![],
            frames: vec![frame(1, None, [0.; 3])],
        });
        let mut arena = ModelArena::default();
        let model = arena.create_model().unwrap();
        let visual = arena
            .load_parsed_into_model(model, source)
            .unwrap()
            .frames()[0];
        arena.loaded_visual_resources =
            Some(crate::loaded_visual_resources::LoadedVisualResources::new().unwrap());
        arena
            .loaded_visual_resources
            .as_mut()
            .unwrap()
            .inject_failure_after_object_constructor();
        assert!(matches!(
            arena.load_plain_visual_resources(model, &installation),
            Err(ModelError::LoadedVisual(
                crate::loaded_visual_resources::LoadedVisualError::Backend(
                    "injected post-constructor visual failure"
                )
            ))
        ));
        let partial = arena.frame_object_resources(visual).unwrap().unwrap();
        assert!(arena
            .loaded_visual_resources()
            .unwrap()
            .object_mesh(partial)
            .is_ok());
        assert!(matches!(
            arena.load_plain_visual_resources(model, &installation),
            Err(ModelError::LoadedVisual(
                crate::loaded_visual_resources::LoadedVisualError::IncompleteAdmission
            ))
        ));
        arena.close(model).unwrap();
        assert!(arena.frame(visual).is_err());
        assert!(arena
            .loaded_visual_resources()
            .unwrap()
            .object_mesh(partial)
            .is_err());
        drop(installation);
        std::fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn low_level_close_invalidates_content_epoch_and_failed_target_intake_is_owned() {
        let source = Arc::new(Model {
            materials: Vec::new(),
            frames: vec![frame(6, None, [0.; 3])],
        });
        let mut loaded = MaterializedModel::from_parsed(source).unwrap();
        let epoch = loaded.lifecycle_epoch().unwrap();
        loaded.arena.close(loaded.root).unwrap();
        assert!(!loaded.is_complete());
        assert!(loaded.lifecycle_epoch().unwrap() > epoch);
        let mut target = frame(7, None, [0.; 3]);
        target.target = Some(lhr_assets::TargetRecord {
            flags: 0,
            frame_indices: vec![2],
        });
        let failure = MaterializedModel::from_parsed(Arc::new(Model {
            materials: Vec::new(),
            frames: vec![target],
        }))
        .unwrap_err();
        let mut partial = *failure.partial;
        let key = partial.source_frame_keys()[0];
        assert_eq!(
            partial.arena.frame(key).unwrap().owner,
            Some(partial.root.into())
        );
        // Constructor registration remains empty after failed reference intake.
        // Its successfully constructed record is owned and can be closed.
        partial.close().unwrap();
        assert!(partial.source_frame_keys().is_empty());
        assert!(matches!(
            partial.arena.frame(key),
            Err(ModelError::UnknownFrame(_))
        ));
    }

    #[test]
    fn destroyed_parent_detaches_surviving_child_without_releasing_or_invalidating_cache() {
        let mut loaded = MaterializedModel::from_parsed(Arc::new(Model {
            materials: Vec::new(),
            frames: vec![
                frame(6, None, [10., 0., 0.]),
                frame(6, Some(0), [2., 0., 0.]),
            ],
        }))
        .unwrap();
        let keys = loaded.source_frame_keys().to_vec();
        assert_eq!(
            loaded.arena.world_matrix(keys[1]).unwrap().elements[12],
            12.
        );
        loaded.arena.retain(keys[1]).unwrap();
        loaded.close().unwrap();
        assert_eq!(loaded.arena.links(keys[1]).unwrap().parent, None);
        assert_eq!(loaded.arena.frame(keys[1]).unwrap().references, 1);
        assert_eq!(
            loaded.arena.world_matrix(keys[1]).unwrap().elements[12],
            12.
        );
        loaded.arena.release(keys[1]).unwrap();
        assert!(matches!(
            loaded.arena.frame(keys[1]),
            Err(ModelError::UnknownFrame(_))
        ));
    }

    #[test]
    fn retired_later_frame_invalidates_skin_and_rejects_legacy_sampling_before_writes() {
        let mut source = skinned_source();
        let joint = &mut Arc::make_mut(&mut source).frames[1];
        joint.name_bytes = b"bone".to_vec();
        let mut loaded = MaterializedModel::from_parsed(source.clone()).unwrap();
        loaded.prepare_skin_pose().unwrap();
        let keys = loaded.source_frame_keys().to_vec();
        let animation = crate::skeletal_animation::SkeletalAnimation::new(
            &source,
            synthetic_joint_animation(),
            &keys,
        )
        .unwrap();
        let before = *loaded.arena.state(keys[1]).unwrap();
        loaded.arena.release(keys[2]).unwrap();
        assert!(!loaded.is_complete());
        assert!(loaded.skin_pose().is_none());
        assert_eq!(
            loaded.evaluate_skeletal_animation(&animation, 200),
            Err(ModelError::AnimationIdentity)
        );
        assert_eq!(*loaded.arena.state(keys[1]).unwrap(), before);
        assert_eq!(loaded.world_matrices(), Err(ModelError::IncompleteModel));
    }

    #[test]
    fn nested_unavailable_close_locks_even_an_empty_completed_prefix() {
        let mut arena = ModelArena::default();
        let outer = arena.create_model().unwrap();
        let inner = arena.create_model().unwrap();
        let other = arena.create_model().unwrap();
        let mesh = arena
            .insert(I3dFrameState::mesh(), None, Vec::new(), Vec::new(), None)
            .unwrap();
        arena.add_frame(inner, mesh).unwrap();
        arena.release(mesh).unwrap();
        arena.add_frame(outer, inner.root()).unwrap();
        arena.release(inner.root()).unwrap();
        assert_eq!(
            arena.close(outer),
            Err(ModelError::Frame(FrameError::UnsupportedDestruction(mesh)))
        );
        assert_eq!(arena.frame(inner.root()).unwrap().owner, Some(outer.into()));
        assert_eq!(
            arena.add_frame(other, inner.root()),
            Err(ModelError::CloseIncomplete(outer))
        );
        assert_eq!(
            arena.delete_frame(outer, inner.root()),
            Err(ModelError::CloseIncomplete(outer))
        );
        arena.retain(mesh).unwrap();
        arena.close(outer).unwrap();
        assert!(matches!(
            arena.frame(inner.root()),
            Err(ModelError::UnknownFrame(_))
        ));
        assert_eq!(arena.frame(mesh).unwrap().references, 1);
        assert_eq!(arena.frame(mesh).unwrap().owner, None);
    }

    #[test]
    fn deep_model_ownership_is_guarded_and_failed_close_can_resume() {
        let mut arena = ModelArena::default();
        let root = arena.create_model().unwrap();
        let mut last = root;
        for _ in 0..80 {
            let child = arena.create_model().unwrap();
            arena.add_frame(last, child.root()).unwrap();
            arena.release(child.root()).unwrap();
            last = child;
        }
        let blocked = match arena.close(root) {
            Err(ModelError::NestedDestructionUnavailable(key)) => key,
            other => panic!("unexpected nested close result: {other:?}"),
        };
        arena.retain(blocked).unwrap();
        arena.close(root).unwrap();
        assert!(arena.frame(blocked).is_ok());
        arena.release(blocked).unwrap();
        assert!(matches!(
            arena.frame(last.root()),
            Err(ModelError::UnknownFrame(_))
        ));
    }

    #[test]
    fn reference_growth_stays_within_the_native_signed_positive_domain() {
        let mut arena = ModelArena::default();
        let root = arena.create_model().unwrap();
        let index = arena.frame_index(root.root()).unwrap();
        arena.frames[index].references = i32::MAX as u32;
        assert_eq!(
            arena.retain(root.root()),
            Err(ModelError::ReferenceOverflow(root.root()))
        );
        assert_eq!(
            arena.frame(root.root()).unwrap().references,
            i32::MAX as u32
        );
        arena.release(root.root()).unwrap();
        assert_eq!(
            arena.frame(root.root()).unwrap().references,
            i32::MAX as u32 - 1
        );
    }

    #[test]
    fn validates_parent_without_returning_empty_success() {
        let source = Arc::new(Model {
            materials: Vec::new(),
            frames: vec![frame(1, Some(1), [0.; 3])],
        });
        let failure = MaterializedModel::from_parsed(source).unwrap_err();
        assert_eq!(
            failure.error,
            ModelError::InvalidParent {
                index: 0,
                parent: 1
            }
        );
        assert!(failure.partial.source_frame_keys().is_empty());
        assert!(!failure.partial.is_complete());
    }

    #[test]
    fn lookup_borrows_owned_link_order_and_rejects_deleted_or_foreign_frames() {
        use crate::frame_lookup::{
            self, FrameLookupBackend, FrameLookupError, ModelFrameLookup, SCRIPT_FIND_FLAGS,
        };
        let source = Arc::new(Model {
            materials: vec![],
            frames: vec![frame(6, None, [0.; 3]), frame(6, None, [0.; 3])],
        });
        let mut loaded = MaterializedModel::from_parsed(source.clone()).unwrap();
        let keys = loaded.source_frame_keys().to_vec();
        let root = loaded.root();
        let (root_ref, child_ref) = {
            let lookup = ModelFrameLookup::borrow(loaded.arena(), true);
            let root_ref = lookup.reference(root).unwrap();
            let first = lookup.reference(keys[0]).unwrap();
            let last = lookup.reference(keys[1]).unwrap();
            // LinkTo prepends: actual child order differs from source file order.
            assert_eq!(lookup.frame(root_ref).unwrap().child, Some(last));
            assert_eq!(
                frame_lookup::get_child_frame(&lookup, root_ref, b"FIXTURE", SCRIPT_FIND_FLAGS, 3),
                Ok(Some(last))
            );
            assert_eq!(
                frame_lookup::get_child_frame(&lookup, first, b"fixture", SCRIPT_FIND_FLAGS, 1),
                Ok(Some(first))
            );
            assert_eq!(
                frame_lookup::get_child_frame(&lookup, root_ref, b"", SCRIPT_FIND_FLAGS, 3),
                Err(FrameLookupError::UnsupportedName)
            );
            assert_eq!(loaded.arena().frame(keys[1]).unwrap().references, 1);
            (root_ref, last)
        };
        let other = MaterializedModel::from_parsed(source).unwrap();
        let foreign = ModelFrameLookup::borrow(other.arena(), true);
        assert_eq!(
            foreign.frame(child_ref).unwrap_err(),
            FrameLookupError::StaleFrame(child_ref)
        );
        loaded.close().unwrap();
        let lookup = ModelFrameLookup::borrow(loaded.arena(), true);
        assert_eq!(
            lookup.frame(child_ref).unwrap_err(),
            FrameLookupError::StaleFrame(child_ref)
        );
        assert_eq!(
            frame_lookup::get_child_frame(&lookup, root_ref, b"fixture", SCRIPT_FIND_FLAGS, 3),
            Ok(None)
        );
        assert_eq!(
            lookup.reference(keys[1]),
            Err(FrameLookupError::StaleFrame(child_ref))
        );
        assert_eq!(loaded.arena().frame(root).unwrap().references, 1);
    }

    #[test]
    fn actor_child_search_reads_local_original_name_and_preserves_script_full_name_search() {
        use crate::actor_frames::{ModelActorFrames, ACTOR_FIND_FLAGS};
        use crate::frame_lookup::{get_child_frame, ModelFrameLookup, SCRIPT_FIND_FLAGS};
        let mut target = frame(7, None, [0.; 3]);
        target.name_bytes = b"targetE".to_vec();
        target.target = Some(lhr_assets::TargetRecord {
            flags: 0,
            frame_indices: vec![],
        });
        let mut loaded = MaterializedModel::from_parsed(Arc::new(Model {
            materials: vec![],
            frames: vec![target],
        }))
        .unwrap();
        let key = loaded.source_frame_keys()[0];
        // Import the two distinct native fields as a test state. This does not
        // implement SetModelName's allocation or registration side effects.
        let index = loaded.arena.frame_index(key).unwrap();
        loaded.arena.frames[index].name_bytes = b"prefix.targetE".to_vec();
        let lookup = ModelFrameLookup::borrow(loaded.arena(), true);
        let root = lookup.reference(loaded.root()).unwrap();
        let target = lookup.reference(key).unwrap();
        assert_eq!(
            get_child_frame(&lookup, root, b"prefix.targetE", SCRIPT_FIND_FLAGS, 2),
            Ok(Some(target))
        );
        assert_eq!(
            get_child_frame(&lookup, root, b"targetE", SCRIPT_FIND_FLAGS, 2),
            Ok(None)
        );
        let backend = ModelActorFrames::borrow(loaded.arena_mut(), true);
        assert_eq!(
            backend.find_child_frame(root, b"targetE", ACTOR_FIND_FLAGS, 1),
            Ok(Some(target))
        );
        assert_eq!(
            backend.find_child_frame(root, b"prefix.targetE", ACTOR_FIND_FLAGS, 1),
            Ok(None)
        );
    }

    #[test]
    fn original_name_null_state_follows_constructor_and_zero_length_load_image() {
        let mut empty = frame(6, None, [0.; 3]);
        empty.name_bytes.clear();
        let loaded = MaterializedModel::from_parsed(Arc::new(Model {
            materials: vec![],
            frames: vec![empty, frame(6, None, [0.; 3])],
        }))
        .unwrap();
        assert_eq!(
            loaded
                .arena()
                .frame(loaded.root())
                .unwrap()
                .original_name_bytes,
            None
        );
        let keys = loaded.source_frame_keys();
        assert_eq!(
            loaded.arena().frame(keys[0]).unwrap().original_name_bytes,
            None
        );
        assert_eq!(
            loaded
                .arena()
                .frame(keys[1])
                .unwrap()
                .original_name_bytes
                .as_deref(),
            Some(b"fixture".as_slice())
        );
    }
    #[test]
    fn scene_resource_stage_rejects_unbound_and_unimplemented_effects() {
        use crate::scene_ownership::{SceneCloseEffect, SceneOwnerError};
        let mut arena = ModelArena::default();
        let scene = arena.construct_scene_owner_prefix().unwrap();
        for effect in [
            SceneCloseEffect::FreeUnusedVertexBuffers,
            SceneCloseEffect::FreeUnusedIndexBuffers,
        ] {
            assert!(
                matches!(arena.apply_scene_loaded_resource_effect(scene, effect),
                Err(ModelError::Scene(SceneOwnerError::BackendUnavailable(actual))) if actual == effect)
            );
        }
        assert!(arena.loaded_visual_resources().is_none());
        arena.visual_resource_owner_mut().unwrap();
        let owner = arena.loaded_visual_resources().unwrap() as *const _;
        assert!(matches!(
            arena
                .apply_scene_loaded_resource_effect(scene, SceneCloseEffect::UnloadManagedTextures),
            Err(ModelError::Scene(SceneOwnerError::BackendUnavailable(
                SceneCloseEffect::UnloadManagedTextures
            )))
        ));
        arena
            .apply_scene_loaded_resource_effect(scene, SceneCloseEffect::FreeUnusedVertexBuffers)
            .unwrap();
        arena
            .apply_scene_loaded_resource_effect(scene, SceneCloseEffect::FreeUnusedIndexBuffers)
            .unwrap();
        assert_eq!(arena.loaded_visual_resources().unwrap() as *const _, owner);
        assert_eq!(
            arena.scene(scene).unwrap().close_phase(),
            crate::scene_ownership::ClosePhase::Idle
        );
    }
    fn bare_frame(arena: &mut ModelArena) -> FrameKey {
        arena
            .insert(I3dFrameState::model(), None, Vec::new(), Vec::new(), None)
            .unwrap()
    }
    #[test]
    fn release_1aae0_refcount_transitions() {
        // RVA 0x1aae0: pre-decrement; >0 returns it; else destroy + 0.
        // Dummy kind: the refcount prefix is kind-independent and the dummy
        // destroy tail needs no model record (Model-kind frames destroy
        // through their owning LoadedModel instead).
        let mut arena = ModelArena::default();
        let key = arena
            .insert(I3dFrameState::dummy(), None, Vec::new(), Vec::new(), None)
            .unwrap();
        let index = arena.frame_index(key).unwrap();
        arena.frames[index].references = 2;
        // Destroy-tail slot hygiene: the registry entry dies with the frame.
        arena
            .set_frame_callback(
                key,
                Some(crate::frame_callback::FrameCallbackToken(5)),
                0x1e00,
            )
            .unwrap();
        assert!(arena.callbacks.has_slot(key));
        arena.release(key).unwrap();
        assert!(arena.frame(key).is_ok());
        assert_eq!(arena.frames[arena.frame_index(key).unwrap()].references, 1);
        assert!(arena.callbacks.has_slot(key));
        arena.release(key).unwrap();
        assert!(arena.frame(key).is_err());
        assert!(!arena.callbacks.has_slot(key));
        assert_eq!(arena.last_destroyed_frame, Some(key));
        // Dead stable keys never identify a later allocation.
        assert!(arena.release(key).is_err());
    }
    #[test]
    fn detach_from_owner_removes_membership_only() {
        // RVA 0x1ab00: ownerless no-op; MODEL removal keeps hierarchy links.
        let mut arena = ModelArena::default();
        let lone = bare_frame(&mut arena);
        assert_eq!(arena.detach_from_owner(lone), Ok(()));
        let model = arena.create_model().unwrap();
        let member = bare_frame(&mut arena);
        // Native-faithful membership: retain + capacity growth + cycle check.
        arena.add_frame(model, member).unwrap();
        // Graph hierarchy links are untouched by owner-detach: link the
        // member under a real parent, then prove the links survive.
        let parent = bare_frame(&mut arena);
        arena.graph.add_child(parent, member).unwrap();
        assert_eq!(arena.detach_from_owner(member), Ok(()));
        assert!(arena.frames[arena.frame_index(member).unwrap()]
            .owner
            .is_none());
        assert_eq!(arena.graph.links(member).unwrap().parent, Some(parent));
        assert_eq!(arena.graph.links(parent).unwrap().child, Some(member));
        assert!(!arena.models[arena.model_index(model).unwrap()]
            .frames
            .contains(&member));
        // Double-detach is a clean no-op; unknown frames error.
        assert_eq!(arena.detach_from_owner(member), Ok(()));
        assert_eq!(
            arena.detach_from_owner(FrameKey(7777)),
            Err(ModelError::UnknownFrame(FrameKey(7777)))
        );
    }
    #[test]
    fn duplicate_frame_copies_words_names_and_callback() {
        // RVA 0x1c5b0: masked flags + UPDATE, count+1, property, names, callback.
        let mut arena = ModelArena::default();
        // Name with a model prefix, built entirely through admitted setters:
        // insert admits orig "fixture" (Offset(0)), SetModelName derives
        // name "taxi.fixture" with pointer Offset(5).
        let src = arena
            .insert(
                I3dFrameState::model(),
                Some(0),
                b"fixture".to_vec(),
                Vec::new(),
                None,
            )
            .unwrap();
        arena.set_frame_model_name(src, b"taxi").unwrap();
        assert_eq!(
            arena.frames[arena.frame_index(src).unwrap()].name_bytes,
            b"taxi.fixture"
        );
        let dst = bare_frame(&mut arena);
        let before = arena.graph.state(dst).unwrap().update_count;
        arena.set_frame_property(src, Some(b"color=red")).unwrap();
        arena
            .set_frame_callback(
                src,
                Some(crate::frame_callback::FrameCallbackToken(11)),
                0x1e00,
            )
            .unwrap();
        arena.duplicate_frame(dst, src).unwrap();
        // Common words: local/scale/rotation verbatim, masked flags + UPDATE.
        assert_eq!(
            arena.graph.state(dst).unwrap().local,
            arena.graph.state(src).unwrap().local
        );
        assert_eq!(
            arena.graph.state(dst).unwrap().flags & 0x4000_0000,
            0x4000_0000
        );
        assert_eq!(
            arena.graph.state(dst).unwrap().update_count,
            before.wrapping_add(1)
        );
        // Property + callback + names copied.
        assert_eq!(
            arena.frames[arena.frame_index(dst).unwrap()].properties,
            b"color=red"
        );
        assert_eq!(
            arena.frame_callback(dst).unwrap(),
            Some(crate::frame_callback::FrameCallbackToken(11))
        );
        assert_eq!(
            arena.frames[arena.frame_index(dst).unwrap()].name_bytes,
            b"taxi.fixture"
        );
        assert_eq!(
            arena.frames[arena.frame_index(dst).unwrap()].original_name_bytes,
            Some(b"fixture".to_vec())
        );
        // Admitted-offset path: pointer mirrors the source word.
        assert_eq!(
            arena.frames[arena.frame_index(dst).unwrap()].name_pointer,
            crate::frame_fast_lookup::OriginalFrameName::Offset(5)
        );
        // copy_slot branches: pre-set dst token + token-less source evicts;
        // dst token + src token overwrites with the source token.
        let plain_src = bare_frame(&mut arena);
        let plain_dst = bare_frame(&mut arena);
        arena
            .set_frame_callback(
                plain_dst,
                Some(crate::frame_callback::FrameCallbackToken(99)),
                0x1e00,
            )
            .unwrap();
        arena.duplicate_frame(plain_dst, plain_src).unwrap();
        assert_eq!(arena.frame_callback(plain_dst).unwrap(), None);
        arena
            .set_frame_callback(
                plain_dst,
                Some(crate::frame_callback::FrameCallbackToken(98)),
                0x1e00,
            )
            .unwrap();
        arena.duplicate_frame(plain_dst, src).unwrap();
        assert_eq!(
            arena.frame_callback(plain_dst).unwrap(),
            Some(crate::frame_callback::FrameCallbackToken(11))
        );
        // Unknown source maps the 0x80000007 word; source untouched.
        assert_eq!(
            arena.duplicate_frame(dst, FrameKey(7777)),
            Err(ModelError::UnknownFrame(FrameKey(7777)))
        );
        // Empty-named source clears both names and skips registration.
        let empty_src = bare_frame(&mut arena);
        let empty_dst = bare_frame(&mut arena);
        arena.duplicate_frame(empty_dst, empty_src).unwrap();
        assert!(arena.frames[arena.frame_index(empty_dst).unwrap()]
            .name_bytes
            .is_empty());
        assert!(arena.frames[arena.frame_index(empty_dst).unwrap()]
            .original_name_bytes
            .is_none());
        // Empty names skip registration with Null admission fields.
        assert!(arena.frames[arena.frame_index(empty_dst).unwrap()].name_is_null);
        assert_eq!(
            arena.frames[arena.frame_index(empty_dst).unwrap()].name_pointer,
            crate::frame_fast_lookup::OriginalFrameName::Null
        );
        assert_eq!(
            arena.graph.state(empty_dst).unwrap().flags
                & crate::frame_fast_lookup::FAST_FRAME_TREE_FLAG,
            0
        );
    }
    #[test]
    fn set_frame_callback_masks_flags_and_orders_store_before_or() {
        // RVA 0x1b3c0: mask first; null clears only; non-null stores then ORs.
        let mut arena = ModelArena::default();
        let key = bare_frame(&mut arena);
        arena
            .set_frame_callback(
                key,
                Some(crate::frame_callback::FrameCallbackToken(7)),
                0xFFFF,
            )
            .unwrap();
        assert_eq!(arena.graph.state(key).unwrap().flags & 0x1e00, 0x1e00);
        assert_eq!(
            arena.frame_callback(key).unwrap(),
            Some(crate::frame_callback::FrameCallbackToken(7))
        );
        // Unmasked high bits untouched: UPDATE bit from the ctor stays.
        assert_ne!(arena.graph.state(key).unwrap().flags & 0x40000000, 0);
        arena.set_frame_callback(key, None, 0x0e00).unwrap();
        assert_eq!(arena.graph.state(key).unwrap().flags & 0x1e00, 0x1000);
        arena
            .set_frame_callback(key, None, crate::frame_callback::CALLBACK_MASK)
            .unwrap();
        assert_eq!(arena.graph.state(key).unwrap().flags & 0x1e00, 0);
        assert_eq!(arena.frame_callback(key).unwrap(), None);
        // Null never stores.
        let other = bare_frame(&mut arena);
        arena.set_frame_callback(other, None, 0x1e00).unwrap();
        assert_eq!(arena.frame_callback(other).unwrap(), None);
    }
    #[test]
    fn set_frame_property_delete_first_empty_is_null() {
        // RVA 0x1c700: delete-first; null/empty publish empty; exact bytes.
        let mut arena = ModelArena::default();
        let key = bare_frame(&mut arena);
        arena.set_frame_property(key, Some(b"ab")).unwrap();
        assert_eq!(
            arena.frames[arena.frame_index(key).unwrap()].properties,
            b"ab"
        );
        arena.set_frame_property(key, None).unwrap();
        assert!(arena.frames[arena.frame_index(key).unwrap()]
            .properties
            .is_empty());
        arena.set_frame_property(key, Some(b"")).unwrap();
        assert!(arena.frames[arena.frame_index(key).unwrap()]
            .properties
            .is_empty());
        // strlen truncation at first NUL.
        arena.set_frame_property(key, Some(b"x suffix")).unwrap();
        assert_eq!(
            arena.frames[arena.frame_index(key).unwrap()].properties,
            b"x"
        );
        // Replacement leaves no tail residue.
        arena.set_frame_property(key, Some(b"longpayload")).unwrap();
        arena.set_frame_property(key, Some(b"a")).unwrap();
        assert_eq!(
            arena.frames[arena.frame_index(key).unwrap()].properties,
            b"a"
        );
    }
    #[test]
    fn open_tail_publishes_filename_and_propagates_conditionally() {
        // RVA 0x335a0 tail: fresh descriptor (ref 1) + conditional SetName().
        let mut arena = ModelArena::default();
        let model = arena.create_model().unwrap();
        // Empty root name: filename published, no propagate, word 0.
        assert_eq!(
            arena.finish_original_model_open(model, b"car.4ds").unwrap(),
            0
        );
        let key = arena.model_filename(model).unwrap().unwrap();
        assert_eq!(arena.filename(key).unwrap().bytes(), b"car.4ds");
        // Second publish without close: host ordering error (native always
        // Closes first, so no HRESULT exists for this path).
        assert_eq!(
            arena.finish_original_model_open(model, b"x"),
            Err(ModelError::FilenameAlreadyOwned(model))
        );
        arena.close(model).unwrap();
        arena.release(model.root()).unwrap();
        // Named root propagates the prefix to owned members.
        let model = arena.create_model().unwrap();
        arena.set_frame_name(model.root(), Some(b"car")).unwrap();
        let member = arena
            .insert(
                I3dFrameState::dummy(),
                Some(0),
                b"w".to_vec(),
                Vec::new(),
                None,
            )
            .unwrap();
        arena.add_frame(model, member).unwrap();
        assert_eq!(
            arena.finish_original_model_open(model, b"car.4ds").unwrap(),
            0
        );
        assert_eq!(arena.frame(member).unwrap().name_bytes, b"car.w");
        arena.close(model).unwrap();
        arena.release(model.root()).unwrap();
        // add_frame retained the member (+1): release the held reference too.
        arena.release(member).unwrap();
        assert_eq!(arena.live_frame_count(), 0);
    }
    #[test]
    fn rename_frame_first_propagate_second_and_residue() {
        // RVA 0x33b30: frame rename first, propagate second; the root rename
        // is retained when propagation runs (and on its failure paths).
        let mut arena = ModelArena::default();
        let model = arena.create_model().unwrap();
        let member = arena
            .insert(
                I3dFrameState::dummy(),
                Some(0),
                b"w".to_vec(),
                Vec::new(),
                None,
            )
            .unwrap();
        arena.add_frame(model, member).unwrap();
        arena.rename_original_model(model, Some(b"car")).unwrap();
        assert_eq!(arena.frame(model.root()).unwrap().name_bytes, b"car");
        assert_eq!(arena.frame(member).unwrap().name_bytes, b"car.w");
        // Empty rename takes the ResetModelName path on members.
        arena.rename_original_model(model, None).unwrap();
        assert_eq!(arena.frame(member).unwrap().name_bytes, b"w");
        // Null root + member keeps local names, no error (B-4 pin).
        let model2 = arena.create_model().unwrap();
        let member2 = arena
            .insert(
                I3dFrameState::dummy(),
                Some(0),
                b"local".to_vec(),
                Vec::new(),
                None,
            )
            .unwrap();
        arena.add_frame(model2, member2).unwrap();
        arena.rename_original_model(model2, None).unwrap();
        assert_eq!(arena.frame(member2).unwrap().name_bytes, b"local");
        arena.close(model2).unwrap();
        arena.release(model2.root()).unwrap();
        arena.release(member2).unwrap();
        arena.close(model).unwrap();
        arena.release(model.root()).unwrap();
        arena.release(member).unwrap();
        assert_eq!(arena.live_frame_count(), 0);
    }
    #[test]
    fn offd_counts_sum_and_alphabetical_orders_with_duplicates() {
        // RVAs 0x1b600/0x1b680/0x1b6b0: seed-1 in-order count + publish.
        let mut arena = ModelArena::default();
        let root = bare_frame(&mut arena);
        // Single node counts 1; empty publish lists just itself.
        assert_eq!(arena.offd_count_frames(root).unwrap(), 1);
        let mut out = Vec::new();
        arena.offd_alphabetical_list(root, &mut out).unwrap();
        assert_eq!(out, vec![root]);
        // Chain via ff edges: root -> left a, right z (insertion order kept).
        let a = bare_frame(&mut arena);
        let z = bare_frame(&mut arena);
        let ri = arena.frame_index(root).unwrap();
        arena.frames[ri].ff_left = Some(a);
        arena.frames[ri].ff_right = Some(z);
        assert_eq!(arena.offd_count_frames(root).unwrap(), 3);
        let mut out = Vec::new();
        arena.offd_alphabetical_list(root, &mut out).unwrap();
        assert_eq!(out, vec![a, root, z]);
    }
    fn parsed_model(frames: Vec<lhr_assets::Frame>) -> std::sync::Arc<lhr_assets::Model> {
        std::sync::Arc::new(lhr_assets::Model {
            frames,
            materials: vec![],
        })
    }
    #[test]
    fn duplicate_frame_field_copy_masks_and_keeps() {
        // RVA 0x1c5b0 field step in isolation (no link/HR/registration
        // steps): masked source bits + KEEP from the destination record +
        // UPDATE. Ctor word 0x4000003d masked by 0x0fa73e9f keeps 0x1d
        // (bit 22 is masked out); staged KEEP bits 0x408000 survive; plus
        // UPDATE gives exactly 0x4040801d.
        let mut arena = ModelArena::default();
        let src = bare_frame(&mut arena);
        let dst = bare_frame(&mut arena);
        arena.graph.projected_state_mut(src).unwrap().flags |= 0x8000;
        arena.graph.projected_state_mut(dst).unwrap().flags |= 0x400000 | 0x8000;
        arena.duplicate_frame(dst, src).unwrap();
        assert_eq!(arena.graph.state(dst).unwrap().flags, 0x4040_801d);
        assert_eq!(
            arena.graph.state(dst).unwrap().update_count,
            arena.graph.state(src).unwrap().update_count.wrapping_add(1)
        );
    }
    #[test]
    fn live_children_memberless_flagged_child_queues_against_own_dup() {
        // B-3: native queues GetTarget(frm) unconditionally; with no live
        // owner the relink resolves the dup by its copied orig name
        // (self-target), instead of erroring. Dummy kind keeps the frame
        // releasable at test tail (model-kind ownerless frames are not).
        let mut arena = ModelArena::default();
        let src = arena.create_model().unwrap();
        let dst = arena.create_model().unwrap();
        let lone = arena
            .insert(I3dFrameState::dummy(), None, Vec::new(), Vec::new(), None)
            .unwrap();
        arena.graph.projected_state_mut(lone).unwrap().flags |= 0x4000;
        arena.graph.add_child(src.root(), lone).unwrap();
        let queues = arena
            .duplicate_live_children(dst, dst.root(), src.root())
            .unwrap();
        assert_eq!(queues.targets.len(), 1);
        let members = arena.model(dst).unwrap().frames.clone();
        assert_eq!(members.len(), 1);
        let dup = members[0];
        assert_eq!(queues.targets[0], (dup, dup));
        for model in [src, dst] {
            arena.close(model).unwrap();
            arena.release(model.root()).unwrap();
        }
        // The dup died with dst members; lone was never a model member.
        arena.release(lone).unwrap();
        assert_eq!(arena.live_frame_count(), 0);
    }
    #[test]
    fn live_hierarchy_skips_relink_for_non_target_queue_entries() {
        // B-follow-up: a memberless flagged dummy queues (dup, dup), but the
        // hierarchy relink skips it (no registered target state) instead of
        // failing. Real Target-kind entries still relink (close-first test).
        let mut arena = ModelArena::default();
        let src = arena.create_model().unwrap();
        let dst = arena.create_model().unwrap();
        let lone = arena
            .insert(
                I3dFrameState::dummy(),
                Some(0),
                b"flagged".to_vec(),
                Vec::new(),
                None,
            )
            .unwrap();
        arena.graph.projected_state_mut(lone).unwrap().flags |= 0x4000;
        arena.add_frame(src, lone).unwrap();
        arena.graph.add_child(src.root(), lone).unwrap();
        arena.duplicate_live_hierarchy(dst, src).unwrap();
        let members = arena.model(dst).unwrap().frames.clone();
        assert_eq!(members.len(), 1);
        // Relink skipped (no target state) but the dup is fully admitted.
        assert_eq!(arena.frame(members[0]).unwrap().name_bytes, b"flagged");
        for model in [src, dst] {
            arena.close(model).unwrap();
            arena.release(model.root()).unwrap();
        }
        arena.release(lone).unwrap();
        assert_eq!(arena.live_frame_count(), 0);
    }
    #[test]
    fn live_children_self_copy_is_rejected() {
        // B-2: copying a hierarchy onto itself would walk live links into
        // its own dups (native hangs/OOMs on the live re-read).
        let mut arena = ModelArena::default();
        let src = arena.create_model().unwrap();
        assert!(matches!(
            arena.duplicate_live_children(src, src.root(), src.root()),
            Err(ModelError::OriginalModelOpenUnavailable(_))
        ));
        arena.close(src).unwrap();
        arena.release(src.root()).unwrap();
        assert_eq!(arena.live_frame_count(), 0);
    }
    #[test]
    fn live_children_singlemesh_without_visuals_skips_dbuild() {
        let mut single = frame(1, None, [0.; 3]);
        single.visual = Some(2);
        single.lods = vec![lhr_assets::Lod {
            distance: 0.,
            uv_only: None,
            vertices: [[0., 0., 0.], [1., 0., 0.], [0., 1., 0.]]
                .map(|position| lhr_assets::Vertex {
                    position,
                    normal: [0., 0., 1.],
                    uv: [0.; 2],
                })
                .to_vec(),
            groups: vec![lhr_assets::FaceGroup {
                material: lhr_assets::UNASSIGNED_MATERIAL,
                indices: vec![0, 1, 2],
            }],
        }];
        single.skin = Some(lhr_assets::SkinRecord {
            lods: vec![lhr_assets::SkinLodRecord { definition: None }],
        });
        single.name = "single".into();
        single.name_bytes = b"single".to_vec();
        let mut arena = ModelArena::default();
        let src = arena.create_model().unwrap();
        arena
            .load_parsed_into_model(src, parsed_model(vec![single]))
            .unwrap();
        let dst = arena.create_model().unwrap();
        let queues = arena
            .duplicate_live_children(dst, dst.root(), src.root())
            .unwrap();
        assert!(queues.targets.is_empty());
        let members = arena.model(dst).unwrap().frames.clone();
        assert_eq!(members.len(), 1);
        assert_eq!(
            arena.state(members[0]).unwrap().kind,
            crate::frame_transform::FrameKind::Singlemesh
        );
        assert_eq!(arena.frame(members[0]).unwrap().name_bytes, b"single");
        // No close/release tail: bufferless singlemesh frames carry the
        // UnsupportedDestruction guard (visual teardown needs admitted
        // object_resources); the test-local arena drops instead. The
        // duplication itself is fully asserted above.
        assert_eq!(arena.live_frame_count(), 4);
    }
    #[test]
    fn live_children_copy_names_transforms_properties_in_sibling_order() {
        // RVA 0x33bf0: snapshot walk, per-frame Duplicate, AddChild/AddFrame/
        // Release order, recursion; MODEL subtrees skipped (separate test).
        let mut one = frame(6, None, [1., 2., 3.]);
        one.name = "one".into();
        one.name_bytes = b"one".to_vec();
        let mut nested = frame(6, Some(0), [4., 5., 6.]);
        nested.name = "nested".into();
        nested.name_bytes = b"nested".to_vec();
        let mut two = frame(6, None, [7., 8., 9.]);
        two.name = "two".into();
        two.name_bytes = b"two".to_vec();
        let mut joint = frame(10, Some(2), [0.; 3]);
        joint.name = "joint".into();
        joint.name_bytes = b"joint".to_vec();
        joint.joint = Some(lhr_assets::JointRecord {
            bone_matrix: SMatrix::identity().elements,
            index: 0,
        });
        let mut arena = ModelArena::default();
        let src = arena.create_model().unwrap();
        arena
            .load_parsed_into_model(src, parsed_model(vec![one, nested, two, joint]))
            .unwrap();
        let dst = arena.create_model().unwrap();
        let queues = arena
            .duplicate_live_children(dst, dst.root(), src.root())
            .unwrap();
        assert!(queues.targets.is_empty());
        let members = arena.model(dst).unwrap().frames.clone();
        assert_eq!(members.len(), 4);
        // DFS pre-order with sibling order. Child links prepend (native
        // AddChild shape), so the chain under the root reads [two, one]
        // with nested under one and joint under two.
        let names: Vec<_> = members
            .iter()
            .map(|&k| arena.frame(k).unwrap().name_bytes.clone())
            .collect();
        assert_eq!(
            names,
            vec![
                b"two".to_vec(),
                b"joint".to_vec(),
                b"one".to_vec(),
                b"nested".to_vec()
            ]
        );
        // Per-name field equality (member order follows links, not load).
        let by_name =
            |model: ModelKey, name: &[u8]| {
                arena.model(model).unwrap().frames.iter().find_map(|&k| {
                    (arena.frame(k).unwrap().name_bytes.as_slice() == name).then_some(k)
                })
            };
        for name in [
            b"one".as_slice(),
            b"nested".as_slice(),
            b"two".as_slice(),
            b"joint".as_slice(),
        ] {
            let (from, to) = (by_name(src, name).unwrap(), by_name(dst, name).unwrap());
            let (s, d) = (arena.state(from).unwrap(), arena.state(to).unwrap());
            assert_eq!(d.kind, s.kind);
            assert_eq!(d.local.elements, s.local.elements);
            // Flag discipline: UPDATE set by the copy; masked source bits
            // preserved. (KEEP/registration bits belong to later hierarchy
            // steps — link HR walks own 0x400000 — and are pinned by the
            // direct field-copy test below.)
            assert_ne!(d.flags & 0x4000_0000, 0);
            assert_eq!(d.flags & 0x0fa7_3e9f, s.flags & 0x0fa7_3e9f);
            assert_eq!(
                arena.frame(to).unwrap().original_name_bytes,
                arena.frame(from).unwrap().original_name_bytes
            );
            assert_eq!(arena.frame(to).unwrap().references, 1);
            assert_eq!(
                arena.frame(to).unwrap().owner,
                Some(crate::scene_ownership::FrameOwner::Model(dst))
            );
        }
        // Hierarchy links mirror the source under the destination root.
        let (two, joint, one, nested) = (
            by_name(dst, b"two").unwrap(),
            by_name(dst, b"joint").unwrap(),
            by_name(dst, b"one").unwrap(),
            by_name(dst, b"nested").unwrap(),
        );
        // Links prepend per child (native AddChild shape), so the last
        // duplicated top-level child heads the chain.
        assert_eq!(arena.links(two).unwrap().parent, Some(dst.root()));
        assert_eq!(arena.links(joint).unwrap().parent, Some(two));
        assert_eq!(arena.links(nested).unwrap().parent, Some(one));
        assert_eq!(arena.links(dst.root()).unwrap().child, Some(one));
        assert_eq!(arena.links(one).unwrap().next, Some(two));
        assert_eq!(arena.links(two).unwrap().next, None);
        for model in [src, dst] {
            arena.close(model).unwrap();
            arena.release(model.root()).unwrap();
        }
        assert_eq!(arena.live_frame_count(), 0);
    }
    #[test]
    fn live_children_model_subtree_skip_and_exotic_kind_prefix() {
        // MODEL children: whole-subtree silent skip. Exotic kinds: failure
        // prefix with committed siblings retained (no rollback).
        let mut keep = frame(6, None, [0.; 3]);
        keep.name = "keep".into();
        keep.name_bytes = b"keep".to_vec();
        let mut arena = ModelArena::default();
        let src = arena.create_model().unwrap();
        arena
            .load_parsed_into_model(src, parsed_model(vec![keep]))
            .unwrap();
        // A MODEL-kind child is skipped with its whole subtree (native
        // continue): flip the member kind through the admitted projection.
        // (link_frame rejects model roots, so the flip is the honest path.)
        let dst = arena.create_model().unwrap();
        let snapshot = arena.model(src).unwrap().frames.clone();
        arena.graph.projected_state_mut(snapshot[0]).unwrap().kind =
            crate::frame_transform::FrameKind::Model;
        let queues = arena
            .duplicate_live_children(dst, dst.root(), src.root())
            .unwrap();
        assert!(queues.targets.is_empty());
        assert!(arena.model(dst).unwrap().frames.is_empty());
        arena.graph.projected_state_mut(snapshot[0]).unwrap().kind =
            crate::frame_transform::FrameKind::Dummy;
        // Flip the member kind to one without a live constructor: the
        // failure prefix keeps already-committed siblings (here none yet —
        // the exotic child is first, so nothing committed and the fresh
        // frame was never created for it).
        let src_members = arena.model(src).unwrap().frames.clone();
        arena
            .graph
            .projected_state_mut(src_members[0])
            .unwrap()
            .kind = crate::frame_transform::FrameKind::Camera;
        let dst2 = arena.create_model().unwrap();
        assert!(matches!(
            arena.duplicate_live_children(dst2, dst2.root(), src.root()),
            Err(ModelError::OriginalModelOpenUnavailable(_))
        ));
        assert!(arena.model(dst2).unwrap().frames.is_empty());
        // Restore the flipped kind: close() would run camera teardown.
        arena
            .graph
            .projected_state_mut(src_members[0])
            .unwrap()
            .kind = crate::frame_transform::FrameKind::Dummy;
        for model in [src, dst, dst2] {
            arena.close(model).unwrap();
            arena.release(model.root()).unwrap();
        }
        assert_eq!(arena.live_frame_count(), 0);
    }
    #[test]
    fn model_frame_duplicate_copies_common_then_dispatches_by_source_kind() {
        // RVA 0x33fd0: frame Duplicate first; Model-kind tails to hierarchy.
        let mut arena = ModelArena::default();
        let dst_model = arena.create_model().unwrap();
        // Non-model source: common copy only, no hierarchy walk.
        // Dummy kind: releasable without a model record at test tail.
        let plain = arena
            .insert(I3dFrameState::dummy(), None, Vec::new(), Vec::new(), None)
            .unwrap();
        arena.set_frame_property(plain, Some(b"tag")).unwrap();
        arena.duplicate_model_frame(dst_model, plain).unwrap();
        // Model source: members replaced with the source hierarchy.
        let src_model = arena.create_model().unwrap();
        let mut named = frame(6, None, [0.; 3]);
        named.name = "m".into();
        named.name_bytes = b"m".to_vec();
        arena
            .load_parsed_into_model(src_model, parsed_model(vec![named]))
            .unwrap();
        arena
            .duplicate_model_frame(dst_model, src_model.root())
            .unwrap();
        let members = arena.model(dst_model).unwrap().frames.clone();
        assert_eq!(members.len(), 1);
        assert_eq!(arena.frame(members[0]).unwrap().name_bytes, b"m");
        // Unowned model-kind root: dispatch misses the model lookup.
        let stray = arena
            .insert(I3dFrameState::model(), None, Vec::new(), Vec::new(), None)
            .unwrap();
        assert!(matches!(
            arena.duplicate_model_frame(dst_model, stray),
            Err(ModelError::OriginalModelOpenUnavailable(_))
        ));
        for model in [src_model, dst_model] {
            arena.close(model).unwrap();
            arena.release(model.root()).unwrap();
        }
        arena.release(plain).unwrap();
        // The stray model-kind root has no owning model to release through;
        // it stays resident (arena drops at test end).
        assert_eq!(arena.live_frame_count(), 1);
    }
}

#[cfg(test)]
mod destroy_model_tests {
    use super::*;

    #[test]
    fn destroy_model_runs_close_once_and_retires_the_root() {
        // LS3DF RVA 0x33480 `I3D_model::~I3D_model`
        // (mafia-re ls3df/I3D/frames/I3d_model.cpp:25-30): body is Close.
        let mut arena = ModelArena::default();
        let model = arena.create_model().unwrap();
        let root = model.root();
        arena.destroy_model(model).unwrap();
        assert!(matches!(
            arena.model(model),
            Err(ModelError::UnknownModel(_))
        ));
        assert!(matches!(
            arena.frame(root),
            Err(ModelError::UnknownFrame(_))
        ));
        assert!(matches!(
            arena.destroy_model(model),
            Err(ModelError::UnknownModel(_))
        ));
    }

    #[test]
    fn destroy_model_releases_members_but_keeps_external_survivors() {
        let mut arena = ModelArena::default();
        let model = arena.create_model().unwrap();
        let member = arena
            .insert(
                I3dFrameState::dummy(),
                None,
                b"m".to_vec(),
                Vec::new(),
                Some([[0.0; 3]; 2]),
            )
            .unwrap();
        arena.add_frame(model, member).unwrap();
        arena.retain(member).unwrap();
        arena.destroy_model(model).unwrap();
        assert!(arena.frame(member).is_ok());
        // Three holds (creator insert + model membership + external retain)
        // minus the model's hold released by Close: creator + external remain.
        assert_eq!(arena.frame(member).unwrap().references, 2);
        arena.release(member).unwrap();
    }

    #[test]
    fn target_frame_create_add_delete_and_unlink_all_children() {
        let mut arena = ModelArena::default();
        let target_a = arena.create_target_frame().unwrap();
        let target_b = arena.create_target_frame().unwrap();
        assert_eq!(arena.state(target_a).unwrap().kind, FrameKind::Target);
        assert_eq!(arena.target_state(target_a).unwrap().flags(), 1);
        assert!(arena.target_state(target_a).unwrap().frames().is_empty());

        let child1 = arena.create_dummy_frame().unwrap();
        let child2 = arena.create_dummy_frame().unwrap();
        let child3 = arena.create_dummy_frame().unwrap();

        // Add child1 & child2 to target_a, self-link is a no-op.
        arena.target_add_frame(target_a, target_a).unwrap();
        assert!(arena.target_state(target_a).unwrap().frames().is_empty());
        arena.target_add_frame(target_a, child1).unwrap();
        arena.target_add_frame(target_a, child2).unwrap();
        assert_eq!(
            arena.target_state(target_a).unwrap().frames(),
            &[child1, child2]
        );
        assert_ne!(arena.state(child1).unwrap().flags & 0x4000, 0);
        assert_ne!(arena.state(child2).unwrap().flags & 0x4000, 0);

        // Re-adding child1 to target_b removes it from target_a first.
        arena.target_add_frame(target_b, child1).unwrap();
        assert_eq!(arena.target_state(target_a).unwrap().frames(), &[child2]);
        assert_eq!(arena.target_state(target_b).unwrap().frames(), &[child1]);
        assert_ne!(arena.state(child1).unwrap().flags & 0x4000, 0);

        // Deleting a non-member is a non-fatal no-op; deleting child1 clears 0x4000.
        arena.target_delete_frame(target_a, child1).unwrap();
        assert_eq!(arena.target_state(target_a).unwrap().frames(), &[child2]);
        arena.target_delete_frame(target_b, child1).unwrap();
        assert!(arena.target_state(target_b).unwrap().frames().is_empty());
        assert_eq!(arena.state(child1).unwrap().flags & 0x4000, 0);
        arena.target_delete_frame(target_a, child2).unwrap();
        assert!(arena.target_state(target_a).unwrap().frames().is_empty());
        assert_eq!(arena.state(child2).unwrap().flags & 0x4000, 0);

        // UnlinkAllFrameChild detaches all direct children while keeping grandchildren intact.
        let parent = arena.create_dummy_frame().unwrap();
        arena.link_frame(child1, Some(parent), 0).unwrap();
        arena.link_frame(child2, Some(parent), 0).unwrap();
        arena.link_frame(child3, Some(child2), 0).unwrap();
        assert_eq!(arena.links(parent).unwrap().child_count, 2);

        arena.unlink_all_frame_children(parent).unwrap();
        assert_eq!(arena.links(parent).unwrap().child_count, 0);
        assert_eq!(arena.links(parent).unwrap().child, None);
        assert_eq!(arena.links(child1).unwrap().parent, None);
        assert_eq!(arena.links(child2).unwrap().parent, None);
        assert_eq!(arena.links(child3).unwrap().parent, Some(child2));

        // Clean release.
        for key in [child3, child2, child1, parent, target_b, target_a] {
            arena.release(key).unwrap();
        }
        assert_eq!(arena.live_frame_count(), 0);
    }

    #[test]
    fn ergonomic_pose_and_tick_wrappers_manage_pose_refcounts_and_blend() {
        let mut arena = ModelArena::default();
        let model = arena.create_model().unwrap();
        let part = arena.create_dummy_frame().unwrap();
        arena.set_frame_name(part, Some(b"neck")).unwrap();
        arena.add_frame(model, part).unwrap();

        // Without a controller yet, SetPoseBlend returns OBJECTNOTFOUND and tick_model returns false.
        assert_eq!(arena.set_model_pose_blend(model, 0.5).unwrap(), 0x8000_0006);
        assert!(!arena.tick_model(model, 16).unwrap());

        let pose = arena.create_pose().unwrap();
        assert_eq!(arena.pose(pose).unwrap().refcount(), 1);
        assert_eq!(arena.set_model_pose_named(model, b"neck", pose).unwrap(), 0);
        assert_eq!(arena.pose(pose).unwrap().refcount(), 2);
        assert_eq!(arena.set_model_pose_blend(model, 0.75).unwrap(), 0);
        assert_eq!(
            arena.original_model_pose_blend(model).unwrap(),
            0.75_f32.to_bits()
        );
        assert!(arena.tick_model(model, 16).unwrap());

        // Destroying model releases its interpolator hold; caller releases creator hold.
        arena.destroy_model(model).unwrap();
        assert_eq!(arena.pose(pose).unwrap().refcount(), 1);
        assert_eq!(arena.release_pose(pose).unwrap(), 0);
        assert!(arena.pose(pose).is_none());
        arena.release(part).unwrap();
    }
}
