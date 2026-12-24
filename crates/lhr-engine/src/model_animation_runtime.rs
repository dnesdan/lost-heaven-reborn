//! Model-owned animation producer and controls. LS3DF SHA256
//! e211c85009440d6c032f2074d79184f074a9a046574648745c2594b4cef178a6,
//! SetAnimation RVA0x337b0; model controls0x33860..0x33a60.
//! Original allocation boundaries remain explicit. No Game selection, loader,
//! scene scheduling or multi-slot blending is supplied here. Model Tick admits
//! callback-free position/rotation/scale channels through the bounded
//! samplers; unsupported work stops at its reached phase without rollback.
#![forbid(unsafe_code)]

use crate::{
    animation_controller::{
        ControllerError, ControllerEvaluationView, ControllerResourceBackend, IPolSet,
        LiveAnimationResource, LiveControllerResourceBackend,
    },
    frame_transform::{FrameKey, I3dFrameGraph},
    interpolator::{
        AllocationId, AnimSetId, EvaluatorId, InterpolatorBackend, InterpolatorSet, TickError,
    },
    model_loading::{LoadedFrame, ModelArena, ModelError, ModelKey},
    model_tick::{
        tick_live_model, tick_live_model_with_times, LiveModelTickOwner, LiveModelTimesOwner,
    },
    rotation_animation::sample_rotation_channel,
    scene_tick::FrameId,
    scene_tick::InterpolatorId,
};
use std::convert::Infallible;

pub const ANIMATION_OUT_OF_MEMORY: u32 = 0x8000_0002;

/// Arena-scoped identity of the actual destination owner. Only the arena can
/// create a token; equal numeric ModelKeys from different arenas stay distinct.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ModelAnimationDestination {
    model: ModelKey,
    reference: crate::script_scheduler::FrameReferenceId,
}
impl ModelAnimationDestination {
    pub fn model(self) -> ModelKey {
        self.model
    }
}

/// Constructor-allocated actual owner. Its Box, IPolSet vectors and shared
/// resources are the allocations; IDs identify them without mirroring state.
#[derive(Debug)]
pub struct ModelControllerAllocation {
    destination: ModelAnimationDestination,
    controller: Box<IPolSet>,
    next_identity: u32,
    /// Host admission guard after an interrupted Tick; not a native field.
    tick_interrupted: bool,
    #[cfg(test)]
    fail_evaluator_after: Option<usize>,
    #[cfg(test)]
    test_callback: Option<TestResourceCallback>,
}
impl ModelControllerAllocation {
    pub fn new(owner: ModelAnimationDestination, allocation_dirty: bool) -> Self {
        Self {
            destination: owner,
            controller: Box::new(IPolSet::new(owner.model.root(), allocation_dirty)),
            next_identity: 0,
            tick_interrupted: false,
            #[cfg(test)]
            fail_evaluator_after: None,
            #[cfg(test)]
            test_callback: None,
        }
    }
    /// The controller's close with the interpolator destructor's pose and
    /// animation-set releases into `poses` and `animation_sets`.
    fn close_with_poses_and_sets<P: crate::animation_controller::PoseBackend>(
        &mut self,
        poses: &mut P,
        animation_sets: &mut crate::animation_set_store::AnimationSetArena,
    ) {
        self.controller
            .close_with_poses(&mut ReleaseAnimationResources { animation_sets }, poses);
    }
    pub(crate) fn storage_bytes(&self) -> Option<usize> {
        self.controller.storage_bytes()
    }
}
impl Drop for ModelControllerAllocation {
    fn drop(&mut self) {
        // Reached with words held only when the arena itself is dropped (an
        // explicit close releases them first); its pose and animation-set
        // registries drop with it, so the words are discarded rather than
        // released.
        self.controller
            .close_with_poses(&mut ReleaseResources, &mut DroppedPoseRegistry);
    }
}

/// The pose words of a controller dropped together with its arena: the
/// registry they name is dropped as well.
struct DroppedPoseRegistry;

impl crate::animation_controller::PoseBackend for DroppedPoseRegistry {
    fn retain_pose(&mut self, _pose: crate::animation_controller::PoseId) {}
    fn release_pose(&mut self, _pose: crate::animation_controller::PoseId) {}
}

#[derive(Debug)]
pub(crate) enum OriginalModelController {
    /// A compatibility import without its resource owner remains unsupported.
    #[allow(dead_code)]
    External(InterpolatorId),
    Owned(ModelControllerAllocation),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ModelControllerAllocationFailure {
    pub hresult: u32,
    pub severity: u32,
    /// The original third ErrorHandler argument is null.
    pub context: Option<()>,
}

/// Invoked only for a model whose controller is absent. Implementations supply
/// the allocation's untouched dirty byte explicitly. Returning None follows
/// the native null-allocation/error-handler path; errors mean the required
/// allocation or handler operation was unavailable/interrupted.
pub trait ModelControllerFactory {
    type Error;
    fn allocate(
        &mut self,
        owner: ModelAnimationDestination,
    ) -> Result<Option<ModelControllerAllocation>, Self::Error>;
    fn allocation_failed(
        &mut self,
        failure: ModelControllerAllocationFailure,
    ) -> Result<(), Self::Error>;
}

#[derive(Debug)]
pub enum ModelAnimationResourceError {
    Model(ModelError),
    IdentityExhausted,
    #[cfg(test)]
    NativeEvaluatorAllocation,
}
#[derive(Debug)]
pub enum ModelAnimationCallError<E> {
    Model(ModelError),
    /// Safe-host domain; native SetAnimation has no invalid-slot guard.
    SlotOutsideDomain,
    Factory(E),
    ForeignControllerAllocation,
    Controller(ControllerError<ModelAnimationResourceError>),
}
impl<E> From<ModelError> for ModelAnimationCallError<E> {
    fn from(error: ModelError) -> Self {
        Self::Model(error)
    }
}

// Actual owner fields perform allocation/reference ownership. These callbacks
// represent destruction order; there is no second refcount or allocation map.
struct ReleaseResources;
impl ControllerResourceBackend for ReleaseResources {
    type Error = Infallible;
    fn allocate_evaluator(&mut self) -> Result<EvaluatorId, Self::Error> {
        unreachable!("close never allocates")
    }
    fn free_evaluator(&mut self, _: EvaluatorId) {}
    fn allocate_storage(&mut self, _: usize) -> Result<AllocationId, Self::Error> {
        unreachable!("close never allocates")
    }
    fn free_storage(&mut self, _: AllocationId) {}
    fn retain_animation(&mut self, _: AnimSetId) {
        unreachable!("close never retains")
    }
    fn release_animation(&mut self, _: AnimSetId) {}
    fn mark_animated(&mut self, _: FrameKey) {
        unreachable!("close never marks frames")
    }
}

// Test-only instrumentation at the existing resource callback boundaries. The
// callback mutates actual arena fields, never a detached binding projection.
#[cfg(test)]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum TestResourceEvent {
    Retain,
    Release,
    AllocateEvaluator,
}
#[cfg(test)]
type TestResourceMutation = dyn FnMut(TestResourceEvent, &mut Vec<FrameKey>, &mut Vec<LoadedFrame>);
#[cfg(test)]
struct TestResourceCallback(Box<TestResourceMutation>);
#[cfg(test)]
impl std::fmt::Debug for TestResourceCallback {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("TestResourceCallback")
    }
}

struct ReleaseAnimationResources<'a> {
    animation_sets: &'a mut crate::animation_set_store::AnimationSetArena,
}
impl ControllerResourceBackend for ReleaseAnimationResources<'_> {
    type Error = Infallible;
    fn allocate_evaluator(&mut self) -> Result<EvaluatorId, Self::Error> {
        unreachable!("close/clear never allocates")
    }
    fn free_evaluator(&mut self, _: EvaluatorId) {}
    fn allocate_storage(&mut self, _: usize) -> Result<AllocationId, Self::Error> {
        unreachable!("close/clear never allocates")
    }
    fn free_storage(&mut self, _: AllocationId) {}
    fn retain_animation(&mut self, _: AnimSetId) {
        unreachable!("close/clear never retains")
    }
    fn release_animation(&mut self, id: AnimSetId) {
        if let Some(key) = crate::animation_set_store::AnimationSetKey::from_anim_set_id(id) {
            let _ = self.animation_sets.release(key);
        }
    }
    fn mark_animated(&mut self, _: FrameKey) {
        unreachable!("close/clear never marks frames")
    }
}

struct LiveResources<'a> {
    graph: &'a mut I3dFrameGraph,
    frames: &'a mut Vec<LoadedFrame>,
    members: &'a mut Vec<FrameKey>,
    animation_sets: &'a mut crate::animation_set_store::AnimationSetArena,
    next_identity: &'a mut u32,
    #[cfg(test)]
    fail_evaluator_after: &'a mut Option<usize>,
    #[cfg(test)]
    test_callback: &'a mut Option<TestResourceCallback>,
}
impl LiveResources<'_> {
    #[cfg(test)]
    fn event(&mut self, event: TestResourceEvent) {
        if let Some(callback) = self.test_callback {
            (callback.0)(event, self.members, self.frames);
        }
    }
    fn identity(&mut self) -> Result<u32, ModelAnimationResourceError> {
        *self.next_identity = self
            .next_identity
            .checked_add(1)
            .ok_or(ModelAnimationResourceError::IdentityExhausted)?;
        Ok(*self.next_identity)
    }
}
impl ControllerResourceBackend for LiveResources<'_> {
    type Error = ModelAnimationResourceError;
    fn allocate_evaluator(&mut self) -> Result<EvaluatorId, Self::Error> {
        #[cfg(test)]
        self.event(TestResourceEvent::AllocateEvaluator);
        #[cfg(test)]
        if let Some(remaining) = self.fail_evaluator_after.as_mut() {
            if *remaining == 0 {
                *self.fail_evaluator_after = None;
                return Err(ModelAnimationResourceError::NativeEvaluatorAllocation);
            }
            *remaining -= 1;
        }
        self.identity().map(EvaluatorId)
    }
    fn free_evaluator(&mut self, _: EvaluatorId) {}
    fn allocate_storage(&mut self, _: usize) -> Result<AllocationId, Self::Error> {
        self.identity().map(AllocationId)
    }
    fn free_storage(&mut self, _: AllocationId) {}
    fn retain_animation(&mut self, id: AnimSetId) {
        if let Some(key) = crate::animation_set_store::AnimationSetKey::from_anim_set_id(id) {
            let _ = self.animation_sets.add_ref(key);
        }
        #[cfg(test)]
        self.event(TestResourceEvent::Retain);
    }
    fn release_animation(&mut self, id: AnimSetId) {
        if let Some(key) = crate::animation_set_store::AnimationSetKey::from_anim_set_id(id) {
            let _ = self.animation_sets.release(key);
        }
        #[cfg(test)]
        self.event(TestResourceEvent::Release);
    }
    fn mark_animated(&mut self, destination: FrameKey) {
        // Live resolution validated the destination. This backend has no
        // callbacks capable of retiring graph nodes between resolution/mark.
        self.graph
            .mark_animated(destination)
            .expect("resolved live destination");
    }
}
fn c_name(name: &[u8]) -> &[u8] {
    &name[..name
        .iter()
        .position(|byte| *byte == 0)
        .unwrap_or(name.len())]
}
impl LiveControllerResourceBackend for LiveResources<'_> {
    fn first_frame_named(&mut self, name: &[u8]) -> Result<Option<(usize, FrameKey)>, Self::Error> {
        for (index, &key) in self.members.iter().enumerate() {
            let frame = key
                .0
                .checked_sub(1)
                .and_then(|slot| self.frames.get(slot as usize))
                .filter(|frame| frame.key == key && frame.is_alive())
                .ok_or(ModelAnimationResourceError::Model(
                    ModelError::AnimationIdentity,
                ))?;
            let local = frame.original_name_bytes.as_deref().unwrap_or(b"");
            if matches!(
                frame.name_pointer,
                crate::frame_fast_lookup::OriginalFrameName::Released { .. }
            ) {
                return Err(ModelAnimationResourceError::Model(
                    ModelError::UnavailableOriginalName(key),
                ));
            }
            if c_name(local) == c_name(name) {
                self.graph
                    .state(key)
                    .map_err(|error| ModelAnimationResourceError::Model(error.into()))?;
                return Ok(Some((index, key)));
            }
        }
        Ok(None)
    }
}

/// Concrete source-host allocation policy for the original loader/cache
/// callers. The Box/IPolSet is the actual controller allocation. Its unwritten
/// dirty byte uses an explicit host false seed; SetAnimation and SetPose set it
/// before use. This is not a native heap observation or recoverable native OOM.
struct HostControllerFactory;
impl ModelControllerFactory for HostControllerFactory {
    type Error = Infallible;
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
        unreachable!("host Box allocation does not return a native null")
    }
}

impl ModelArena {
    /// See [`HostControllerFactory`].
    pub(crate) fn bind_loaded_model_animation(
        &mut self,
        model: ModelKey,
        resource: Option<&LiveAnimationResource>,
    ) -> Result<u32, ModelError> {
        self.set_original_model_animation(model, resource, 0, 1., 0, &mut HostControllerFactory)
            .map_err(|error| ModelError::AnimationBinding(format!("{error:?}")))
    }
    /// `I3D_model::SetAnimation` (LS3DF RVA 0x337b0) for a driver-owned
    /// `AnimationSetKey` from `anim_cache`, with [`HostControllerFactory`].
    pub(crate) fn set_model_animation_set_host(
        &mut self,
        model: ModelKey,
        set: Option<crate::animation_set_store::AnimationSetKey>,
        index: u32,
        weight: f32,
        mode: i32,
    ) -> Result<u32, ModelError> {
        self.set_original_model_animation_set(
            model,
            set,
            index,
            weight,
            mode,
            &mut HostControllerFactory,
        )
        .map_err(|error| ModelError::AnimationBinding(format!("{error:?}")))
    }
    /// `I3D_model::SetPose(name, pose)` (RVA 0x34210) for a game caller,
    /// with the host controller allocation of [`HostControllerFactory`]:
    /// returns the native result word (0 hit, 0x80000006 miss).
    pub(crate) fn set_model_pose_named_host(
        &mut self,
        model: ModelKey,
        frame_name: &[u8],
        pose: crate::animation_controller::PoseId,
    ) -> Result<u32, ModelError> {
        self.set_original_model_pose_named(model, frame_name, pose, &mut HostControllerFactory)
            .map_err(|error| ModelError::AnimationBinding(format!("SetPose: {error:?}")))
    }
    pub(crate) fn admit_cache_animation_source(&self, model: ModelKey) -> Result<(), ModelError> {
        match &self.model(model)?.original_ipol_set {
            None => Ok(()),
            Some(OriginalModelController::External(_)) => {
                Err(ModelError::UnsupportedActiveModelController(model))
            }
            Some(OriginalModelController::Owned(owner)) => {
                if owner.tick_interrupted {
                    return Err(ModelError::UnsupportedActiveModelController(model));
                }
                owner
                    .controller
                    .validate_live_view()
                    .map_err(ModelError::AnimationController)
            }
        }
    }
    /// Native DuplicateHierarchy suffix, after destination Update. Obtain the
    /// source's current slot0 object and retain that same resource; destination
    /// evaluators/clocks are freshly constructed by SetAnimation, never copied.
    pub(crate) fn duplicate_cache_animation(
        &mut self,
        destination: ModelKey,
        source: ModelKey,
    ) -> Result<(), ModelError> {
        let Some(controller) = self.original_model_controller(source)? else {
            return Ok(());
        };
        if let Some(key) = controller.driver_animation(0) {
            self.set_model_animation_set_host(destination, Some(key), 0, 1., 0)?;
            return Ok(());
        }
        let resource = controller.live_animation(0).cloned();
        if resource.is_none() && controller.animation_id(0).is_some() {
            return Err(ModelError::UnsupportedActiveModelController(source));
        }
        // The native call also runs for a source controller with null slot0.
        self.bind_loaded_model_animation(destination, resource.as_ref())?;
        Ok(())
    }
    /// Native `I3D_model::SetAnimation` (LS3DF RVA 0x337b0) bound to a
    /// driver-owned [`crate::animation_set_store::AnimationSetKey`] in
    /// `self.animation_sets`: retains the new set (`AddRef`), releases any
    /// replaced set (`Release`), reads `owner.options` when `mode == 0`, and
    /// binds frame tracks against the model's live frames. A stale key is
    /// refused before allocating a controller or mutating any slot.
    #[allow(clippy::too_many_arguments)]
    pub fn set_original_model_animation_set<F: ModelControllerFactory>(
        &mut self,
        model: ModelKey,
        set: Option<crate::animation_set_store::AnimationSetKey>,
        index: u32,
        weight: f32,
        mode: i32,
        factory: &mut F,
    ) -> Result<u32, ModelAnimationCallError<F::Error>> {
        if index >= 8 {
            return Err(ModelAnimationCallError::SlotOutsideDomain);
        }
        let binding = match set {
            Some(key) => {
                let owner = self.animation_sets.get(key).map_err(|error| {
                    ModelError::AnimationBinding(format!("stale animation set: {error:?}"))
                })?;
                let id = key.to_anim_set_id().ok_or_else(|| {
                    ModelError::AnimationBinding("animation set key overflow".into())
                })?;
                let tracks = owner
                    .anims()
                    .unwrap_or(&[])
                    .iter()
                    .map(|anim| (anim.frame_name.clone(), anim.flags() as u16))
                    .collect();
                Some(crate::animation_controller::DriverAnimationBinding {
                    key,
                    id,
                    default_mode: owner.options as i32,
                    tracks,
                })
            }
            None => None,
        };
        if !self.ensure_pose_owner(model, factory)? {
            return Ok(ANIMATION_OUT_OF_MEMORY);
        }
        let mi = self.model_index(model)?;
        let loaded = &mut self.models[mi];
        let Some(OriginalModelController::Owned(allocation)) = &mut loaded.original_ipol_set else {
            unreachable!("published actual owner")
        };
        let result = allocation.controller.set_driver_animation(
            &mut LiveResources {
                graph: &mut self.graph,
                frames: &mut self.frames,
                members: &mut loaded.frames,
                animation_sets: &mut self.animation_sets,
                next_identity: &mut allocation.next_identity,
                #[cfg(test)]
                fail_evaluator_after: &mut allocation.fail_evaluator_after,
                #[cfg(test)]
                test_callback: &mut allocation.test_callback,
            },
            binding.as_ref(),
            index as usize,
            weight,
            mode,
        );
        match result {
            Ok(()) => Ok(0),
            #[cfg(test)]
            Err(ControllerError::Resource(
                ModelAnimationResourceError::NativeEvaluatorAllocation,
            )) => Ok(ANIMATION_OUT_OF_MEMORY),
            Err(error) => Err(ModelAnimationCallError::Controller(error)),
        }
    }
    /// Native successful/delegate HRESULT, or host/required-boundary failure.
    /// No evaluator Tick occurs here. Even source=None lazily creates an owner.
    #[allow(clippy::too_many_arguments)]
    pub fn set_original_model_animation<F: ModelControllerFactory>(
        &mut self,
        model: ModelKey,
        resource: Option<&LiveAnimationResource>,
        index: u32,
        weight: f32,
        mode: i32,
        factory: &mut F,
    ) -> Result<u32, ModelAnimationCallError<F::Error>> {
        if index >= 8 {
            return Err(ModelAnimationCallError::SlotOutsideDomain);
        }
        let mi = self.model_index(model)?;
        if self.models[mi].closing {
            return Err(ModelError::CloseIncomplete(model).into());
        }
        if matches!(
            self.models[mi].original_ipol_set,
            Some(OriginalModelController::External(_))
        ) {
            return Err(ModelError::UnsupportedActiveModelController(model).into());
        }
        if self.models[mi].original_ipol_set.is_none() {
            let destination = ModelAnimationDestination {
                model,
                reference: self.lookup_reference(model.root()),
            };
            let allocation = factory
                .allocate(destination)
                .map_err(ModelAnimationCallError::Factory)?;
            if allocation
                .as_ref()
                .is_some_and(|allocation| allocation.destination != destination)
            {
                return Err(ModelAnimationCallError::ForeignControllerAllocation);
            }
            // Publish before handler/delegate. None remains genuinely absent;
            // delegate failure preserves a newly published actual owner.
            self.models[mi].original_ipol_set = allocation.map(OriginalModelController::Owned);
            if self.models[mi].original_ipol_set.is_none() {
                factory
                    .allocation_failed(ModelControllerAllocationFailure {
                        hresult: ANIMATION_OUT_OF_MEMORY,
                        severity: 3,
                        context: None,
                    })
                    .map_err(ModelAnimationCallError::Factory)?;
                return Ok(ANIMATION_OUT_OF_MEMORY);
            }
        }
        let loaded = &mut self.models[mi];
        let Some(OriginalModelController::Owned(allocation)) = &mut loaded.original_ipol_set else {
            unreachable!("published actual owner")
        };
        let result = allocation.controller.set_live_animation(
            &mut LiveResources {
                graph: &mut self.graph,
                frames: &mut self.frames,
                members: &mut loaded.frames,
                animation_sets: &mut self.animation_sets,
                next_identity: &mut allocation.next_identity,
                #[cfg(test)]
                fail_evaluator_after: &mut allocation.fail_evaluator_after,
                #[cfg(test)]
                test_callback: &mut allocation.test_callback,
            },
            resource,
            index as usize,
            weight,
            mode,
        );
        match result {
            Ok(()) => Ok(0),
            #[cfg(test)]
            Err(ControllerError::Resource(
                ModelAnimationResourceError::NativeEvaluatorAllocation,
            )) => Ok(ANIMATION_OUT_OF_MEMORY),
            Err(error) => Err(ModelAnimationCallError::Controller(error)),
        }
    }

    /// Lazy-allocate the pose/animation owner (shared SetPose/SetAnimation
    /// prologue). Ok(true) = published owner present; Ok(false) = factory
    /// declined (None) with the OOM word already reported (caller returns
    /// ANIMATION_OUT_OF_MEMORY). Mirrors the set_original_model_animation
    /// publish-before-handler order, including its closing + External
    /// rejections (host boundaries; native has no such flags — unlike the
    /// tick/reset paths the SetPose wrappers deliberately do NOT add a
    /// separate closing check because the shared prologue already carries
    /// it, exactly like SetAnimation).
    fn ensure_pose_owner<F: ModelControllerFactory>(
        &mut self,
        model: ModelKey,
        factory: &mut F,
    ) -> Result<bool, ModelAnimationCallError<F::Error>> {
        let mi = self.model_index(model)?;
        if self.models[mi].closing {
            return Err(ModelError::CloseIncomplete(model).into());
        }
        if matches!(
            self.models[mi].original_ipol_set,
            Some(OriginalModelController::External(_))
        ) {
            return Err(ModelError::UnsupportedActiveModelController(model).into());
        }
        if self.models[mi].original_ipol_set.is_none() {
            let destination = ModelAnimationDestination {
                model,
                reference: self.lookup_reference(model.root()),
            };
            let allocation = factory
                .allocate(destination)
                .map_err(ModelAnimationCallError::Factory)?;
            if allocation
                .as_ref()
                .is_some_and(|allocation| allocation.destination != destination)
            {
                return Err(ModelAnimationCallError::ForeignControllerAllocation);
            }
            // Publish before handler/delegate. None remains genuinely absent;
            // delegate failure preserves a newly published actual owner.
            self.models[mi].original_ipol_set = allocation.map(OriginalModelController::Owned);
            if self.models[mi].original_ipol_set.is_none() {
                factory
                    .allocation_failed(ModelControllerAllocationFailure {
                        hresult: ANIMATION_OUT_OF_MEMORY,
                        severity: 3,
                        context: None,
                    })
                    .map_err(ModelAnimationCallError::Factory)?;
                return Ok(false);
            }
        }
        Ok(true)
    }

    /// RVA 0x33a90 AnimIsOn (LS3DF.dll e211c850…): unsigned index>=8 ->
    /// Upstream working name, not an evidenced original symbol.
    /// false, null controller -> false, else the live slot `on` byte
    /// (typed projection: slot enabled). No Ghidra body in session -> tier
    /// contract per the 0x2b830 standard. Reads the actual owner; no
    /// snapshot cached across callbacks.
    pub fn original_model_animation_is_on(
        &self,
        model: ModelKey,
        index: u32,
    ) -> Result<bool, ModelError> {
        self.model_index(model)?;
        if index >= 8 {
            return Ok(false);
        }
        Ok(self.original_model_controller(model)?.is_some_and(|c| {
            c.state()
                .slots
                .get(index as usize)
                .is_some_and(|s| s.enabled)
        }))
    }

    /// RVA 0x34090 NumInterpolators read-only projection (None -> 0).
    /// Upstream working name, not an evidenced original symbol.
    /// No Ghidra body for the entry -> contract.
    pub fn original_model_num_interpolators(&self, model: ModelKey) -> Result<u32, ModelError> {
        Ok(self
            .original_model_controller(model)?
            .map_or(0, |c| c.num_interpolators()))
    }

    /// RVA 0x340d0 SetPose(set) (LS3DF.dll e211c850…). Ghidra body
    /// Upstream working name, not an evidenced original symbol.
    /// FUN_100340d0 (40 insns, lazy 0xf8 alloc + OOM 0x80000002 + delegate)
    /// -> tier differential. Lazy owner, entry-order application with
    /// dirty-only-on-success; resolve miss -> OBJECTNOTFOUND (0x80000006)
    /// with prefix kept. Words match the native HRESULTs.
    pub fn set_original_model_pose<F: ModelControllerFactory>(
        &mut self,
        model: ModelKey,
        entries: &[crate::animation_controller::PoseSetEntry],
        factory: &mut F,
    ) -> Result<u32, ModelAnimationCallError<F::Error>> {
        if !self.ensure_pose_owner(model, factory)? {
            return Ok(ANIMATION_OUT_OF_MEMORY);
        }
        let mi = self.model_index(model)?;
        let loaded = &mut self.models[mi];
        let Some(OriginalModelController::Owned(allocation)) = &mut loaded.original_ipol_set else {
            unreachable!("published actual owner")
        };
        let result = allocation.controller.set_pose_set(
            &mut LiveResources {
                graph: &mut self.graph,
                frames: &mut self.frames,
                members: &mut loaded.frames,
                animation_sets: &mut self.animation_sets,
                next_identity: &mut allocation.next_identity,
                #[cfg(test)]
                fail_evaluator_after: &mut allocation.fail_evaluator_after,
                #[cfg(test)]
                test_callback: &mut allocation.test_callback,
            },
            &mut self.poses,
            entries,
        );
        match result {
            Ok(()) => Ok(0),
            Err(crate::animation_controller::ControllerError::InvalidResourceIdentity) => {
                Ok(0x8000_0006)
            }
            #[cfg(test)]
            Err(crate::animation_controller::ControllerError::Resource(
                ModelAnimationResourceError::NativeEvaluatorAllocation,
            )) => Ok(ANIMATION_OUT_OF_MEMORY),
            Err(error) => Err(ModelAnimationCallError::Controller(error)),
        }
    }

    /// RVA 0x34170 SetPose(frame,pose): exact-identity destination
    /// Upstream working name, not an evidenced original symbol.
    /// targeting. Ghidra body (42 insn + delegate) -> differential.
    /// Miss -> 0x80000006; OOM -> 0x80000002 via the shared prologue.
    pub fn set_original_model_pose_frame<F: ModelControllerFactory>(
        &mut self,
        model: ModelKey,
        destination: FrameKey,
        pose: crate::animation_controller::PoseId,
        factory: &mut F,
    ) -> Result<u32, ModelAnimationCallError<F::Error>> {
        if !self.ensure_pose_owner(model, factory)? {
            return Ok(ANIMATION_OUT_OF_MEMORY);
        }
        let mi = self.model_index(model)?;
        let loaded = &mut self.models[mi];
        let Some(OriginalModelController::Owned(allocation)) = &mut loaded.original_ipol_set else {
            unreachable!("published actual owner")
        };
        let result = allocation.controller.set_pose_frame(
            &mut LiveResources {
                graph: &mut self.graph,
                frames: &mut self.frames,
                members: &mut loaded.frames,
                animation_sets: &mut self.animation_sets,
                next_identity: &mut allocation.next_identity,
                #[cfg(test)]
                fail_evaluator_after: &mut allocation.fail_evaluator_after,
                #[cfg(test)]
                test_callback: &mut allocation.test_callback,
            },
            &mut self.poses,
            destination,
            pose,
        );
        match result {
            Ok(()) => Ok(0),
            Err(crate::animation_controller::ControllerError::InvalidResourceIdentity) => {
                Ok(0x8000_0006)
            }
            #[cfg(test)]
            Err(crate::animation_controller::ControllerError::Resource(
                ModelAnimationResourceError::NativeEvaluatorAllocation,
            )) => Ok(ANIMATION_OUT_OF_MEMORY),
            Err(error) => Err(ModelAnimationCallError::Controller(error)),
        }
    }

    /// RVA 0x34210 SetPose(name,pose): name-resolved targeting
    /// Upstream working name, not an evidenced original symbol.
    /// (case-sensitive resolve, distinct 0x2ffff owner-search domain
    /// recorded on the helper). Ghidra body (42 insn + delegate) ->
    /// differential. Miss -> 0x80000006; OOM -> 0x80000002.
    pub fn set_original_model_pose_named<F: ModelControllerFactory>(
        &mut self,
        model: ModelKey,
        frame_name: &[u8],
        pose: crate::animation_controller::PoseId,
        factory: &mut F,
    ) -> Result<u32, ModelAnimationCallError<F::Error>> {
        if !self.ensure_pose_owner(model, factory)? {
            return Ok(ANIMATION_OUT_OF_MEMORY);
        }
        let mi = self.model_index(model)?;
        let loaded = &mut self.models[mi];
        let Some(OriginalModelController::Owned(allocation)) = &mut loaded.original_ipol_set else {
            unreachable!("published actual owner")
        };
        let result = allocation.controller.set_pose_named(
            &mut LiveResources {
                graph: &mut self.graph,
                frames: &mut self.frames,
                members: &mut loaded.frames,
                animation_sets: &mut self.animation_sets,
                next_identity: &mut allocation.next_identity,
                #[cfg(test)]
                fail_evaluator_after: &mut allocation.fail_evaluator_after,
                #[cfg(test)]
                test_callback: &mut allocation.test_callback,
            },
            &mut self.poses,
            frame_name,
            pose,
        );
        match result {
            Ok(()) => Ok(0),
            Err(crate::animation_controller::ControllerError::InvalidResourceIdentity) => {
                Ok(0x8000_0006)
            }
            #[cfg(test)]
            Err(crate::animation_controller::ControllerError::Resource(
                ModelAnimationResourceError::NativeEvaluatorAllocation,
            )) => Ok(ANIMATION_OUT_OF_MEMORY),
            Err(error) => Err(ModelAnimationCallError::Controller(error)),
        }
    }

    /// RVA 0x342b0 SetPoseBlend(blend): bit-exact store to every
    /// Upstream working name, not an evidenced original symbol.
    /// interpolator, then changed=1. Absent controller -> 0x80000006 with
    /// no allocation and no effect (never allocates). NO [0,1] clamp.
    /// No Ghidra body for the entry -> contract.
    pub fn set_original_model_pose_blend<F: ModelControllerFactory>(
        &mut self,
        model: ModelKey,
        blend_bits: u32,
        _factory: &mut F,
    ) -> Result<u32, ModelAnimationCallError<F::Error>> {
        let mi = self.model_index(model)?;
        let loaded = &mut self.models[mi];
        let Some(OriginalModelController::Owned(allocation)) = &mut loaded.original_ipol_set else {
            return Ok(0x8000_0006);
        };
        allocation
            .controller
            .set_pose_blend_all(blend_bits)
            .map_err(|guard| {
                ModelAnimationCallError::Controller(match guard {
                    // Guard-only fallible surface: Closed/Poisoned/InvalidView
                    // carry no payload, so the mapping is total. Any other
                    // variant is unreachable by construction (blend stores
                    // cannot fail).
                    ControllerError::Closed => ControllerError::Closed,
                    ControllerError::Poisoned => ControllerError::Poisoned,
                    ControllerError::InvalidView => ControllerError::InvalidView,
                    _ => unreachable!("pose blend guard-only"),
                })
            })?;
        Ok(0)
    }

    /// RVA 0x342e0 SetPoseBlend(blend,set): changed=1 FIRST, then per-entry
    /// Upstream working name, not an evidenced original symbol.
    /// stores; miss keeps dirty+prefix (0x80000006). Absent controller ->
    /// 0x80000006 (never allocates). No Ghidra body -> contract.
    pub fn set_original_model_pose_blend_set<F: ModelControllerFactory>(
        &mut self,
        model: ModelKey,
        blend_bits: u32,
        entries: &[crate::animation_controller::PoseSetEntry],
        _factory: &mut F,
    ) -> Result<u32, ModelAnimationCallError<F::Error>> {
        // Absent (or foreign) controller: OBJECTNOTFOUND with no allocation
        // and no effect — native never allocates on this path (unlike the
        // SetPose entry points, which lazily publish an owner). The factory
        // is deliberately untouched here.
        let mi = self.model_index(model)?;
        let loaded = &mut self.models[mi];
        let Some(OriginalModelController::Owned(allocation)) = &mut loaded.original_ipol_set else {
            return Ok(0x8000_0006);
        };
        let result = allocation.controller.set_pose_blend_set(
            &mut LiveResources {
                graph: &mut self.graph,
                frames: &mut self.frames,
                members: &mut loaded.frames,
                animation_sets: &mut self.animation_sets,
                next_identity: &mut allocation.next_identity,
                #[cfg(test)]
                fail_evaluator_after: &mut allocation.fail_evaluator_after,
                #[cfg(test)]
                test_callback: &mut allocation.test_callback,
            },
            blend_bits,
            entries,
        );
        match result {
            Ok(()) => Ok(0),
            Err(crate::animation_controller::ControllerError::InvalidResourceIdentity) => {
                Ok(0x8000_0006)
            }
            #[cfg(test)]
            Err(crate::animation_controller::ControllerError::Resource(
                ModelAnimationResourceError::NativeEvaluatorAllocation,
            )) => Ok(ANIMATION_OUT_OF_MEMORY),
            Err(error) => Err(ModelAnimationCallError::Controller(error)),
        }
    }

    /// RVA 0x34310 GetPoseBlend read-back: absent/empty -> +0.0 bits,
    /// Upstream working name, not an evidenced original symbol.
    /// else first eligible interpolator's +8 bits exactly. No effect.
    /// No Ghidra body for the entry -> contract.
    pub fn original_model_pose_blend(&self, model: ModelKey) -> Result<u32, ModelError> {
        Ok(self
            .original_model_controller(model)?
            .map_or(0x0000_0000, |c| c.pose_blend()))
    }

    pub fn original_model_controller(
        &self,
        model: ModelKey,
    ) -> Result<Option<&IPolSet>, ModelError> {
        let loaded = self.model(model)?;
        match &loaded.original_ipol_set {
            None => Ok(None),
            Some(OriginalModelController::Owned(allocation)) => Ok(Some(&allocation.controller)),
            Some(OriginalModelController::External(_)) => {
                Err(ModelError::UnsupportedActiveModelController(model))
            }
        }
    }
    pub(crate) fn original_model_controller_mut(
        &mut self,
        model: ModelKey,
    ) -> Result<Option<&mut IPolSet>, ModelError> {
        let mi = self.model_index(model)?;
        match &mut self.models[mi].original_ipol_set {
            None => Ok(None),
            Some(OriginalModelController::Owned(allocation)) => {
                Ok(Some(&mut allocation.controller))
            }
            Some(OriginalModelController::External(_)) => {
                Err(ModelError::UnsupportedActiveModelController(model))
            }
        }
    }
    pub(crate) fn close_original_model_controller(
        &mut self,
        model: ModelKey,
    ) -> Result<(), ModelError> {
        let mi = self.model_index(model)?;
        match &mut self.models[mi].original_ipol_set {
            None => return Ok(()),
            Some(OriginalModelController::External(_)) => {
                return Err(ModelError::UnsupportedActiveModelController(model))
            }
            Some(OriginalModelController::Owned(allocation)) => {
                allocation.close_with_poses_and_sets(&mut self.poses, &mut self.animation_sets)
            }
        }
        // Destruction completed while the owner remained published.
        self.models[mi].original_ipol_set = None;
        Ok(())
    }
    pub fn clear_original_model_animation(&mut self, model: ModelKey) -> Result<(), ModelError> {
        let mi = self.model_index(model)?;
        match &mut self.models[mi].original_ipol_set {
            None => {}
            Some(OriginalModelController::Owned(allocation)) => {
                allocation.controller.clear_with_poses(
                    &mut ReleaseAnimationResources {
                        animation_sets: &mut self.animation_sets,
                    },
                    &mut self.poses,
                )
            }
            Some(OriginalModelController::External(_)) => {
                return Err(ModelError::UnsupportedActiveModelController(model))
            }
        }
        Ok(())
    }
    /// Driver-heap view of `I3D_model::GetAnimationSet` (LS3DF RVA 0x33860):
    /// returns the [`crate::animation_set_store::AnimationSetKey`] bound in
    /// `index`, or `None` when `index >= 8`, no controller exists, or the slot
    /// does not hold a driver animation set.
    pub fn original_model_driver_animation_set(
        &self,
        model: ModelKey,
        index: u32,
    ) -> Result<Option<crate::animation_set_store::AnimationSetKey>, ModelError> {
        self.model(model)?;
        if index >= 8 {
            return Ok(None);
        }
        Ok(self
            .original_model_controller(model)?
            .and_then(|controller| controller.driver_animation(index as usize)))
    }
    pub fn start_original_model_animation(
        &mut self,
        model: ModelKey,
        index: u32,
    ) -> Result<(), ModelError> {
        self.model_index(model)?;
        if index < 8 {
            if let Some(controller) = self.original_model_controller_mut(model)? {
                controller.start_animation(index as usize);
            }
        }
        Ok(())
    }
    pub fn set_original_model_animation_time(
        &mut self,
        model: ModelKey,
        index: u32,
        time: i32,
    ) -> Result<(), ModelError> {
        self.model_index(model)?;
        if index < 8 {
            if let Some(controller) = self.original_model_controller_mut(model)? {
                controller
                    .set_anim_time(index as usize, time)
                    .map_err(ModelError::AnimationController)?;
            }
        }
        Ok(())
    }
    pub fn original_model_animation_time(
        &self,
        model: ModelKey,
        index: u32,
    ) -> Result<i32, ModelError> {
        if index >= 8 {
            self.model(model)?;
            return Ok(0);
        }
        Ok(self
            .original_model_controller(model)?
            .map_or(0, |controller| controller.anim_time(index as usize)))
    }
    pub fn set_original_model_animation_blend(
        &mut self,
        model: ModelKey,
        index: u32,
        blend: f32,
    ) -> Result<(), ModelError> {
        self.model_index(model)?;
        if index < 8 {
            if let Some(controller) = self.original_model_controller_mut(model)? {
                controller
                    .set_anim_blend(index as usize, blend)
                    .map_err(ModelError::AnimationController)?;
            }
        }
        Ok(())
    }
    pub fn original_model_animation_blend(
        &self,
        model: ModelKey,
        index: u32,
    ) -> Result<f32, ModelError> {
        if index >= 8 {
            self.model(model)?;
            return Ok(0.);
        }
        Ok(self
            .original_model_controller(model)?
            .map_or(0., |controller| controller.anim_blend(index as usize)))
    }
    pub fn set_original_model_animation_options(
        &mut self,
        model: ModelKey,
        index: u32,
        options: i32,
    ) -> Result<(), ModelError> {
        self.model_index(model)?;
        if index < 8 {
            if let Some(controller) = self.original_model_controller_mut(model)? {
                controller
                    .set_anim_options(index as usize, options)
                    .map_err(ModelError::AnimationController)?;
            }
        }
        Ok(())
    }
    pub fn original_model_animation_options(
        &self,
        model: ModelKey,
        index: u32,
    ) -> Result<i32, ModelError> {
        if index >= 8 {
            self.model(model)?;
            return Ok(0);
        }
        Ok(self
            .original_model_controller(model)?
            .map_or(0, |controller| controller.anim_options(index as usize)))
    }
}

#[derive(Debug)]
pub enum ModelAnimationTickError {
    Model(ModelError),
    Controller(ControllerError<Infallible>),
    Interpolator(TickError),
    /// Host admission lock after a prior interrupted operation, not a native
    /// poison flag. Close remains available and releases the actual owner.
    Interrupted,
    Unsupported {
        evaluator: Option<EvaluatorId>,
        slot: Option<usize>,
        feature: &'static str,
    },
    Sampling {
        evaluator: EvaluatorId,
        slot: usize,
        message: String,
    },
}
impl From<ModelError> for ModelAnimationTickError {
    fn from(error: ModelError) -> Self {
        Self::Model(error)
    }
}

struct OwnedModelTick<'a> {
    arena: &'a mut ModelArena,
    model: ModelKey,
    pose_written: bool,
    allow_multi_slot_blend: bool,
}
impl LiveModelTickOwner for OwnedModelTick<'_> {
    type Error = ModelAnimationTickError;
    fn active_evaluator_count(&self) -> Result<Option<u32>, Self::Error> {
        self.arena
            .original_model_controller(self.model)?
            .map(|controller| {
                u32::try_from(controller.state().evaluators.count).map_err(|_| {
                    ModelAnimationTickError::Unsupported {
                        evaluator: None,
                        slot: None,
                        feature: "evaluator count exceeds native width",
                    }
                })
            })
            .transpose()
    }
    fn tick_current_controller(&mut self, delta: i32) -> Result<(), Self::Error> {
        let mi = self.arena.model_index(self.model)?;
        let Some(OriginalModelController::Owned(allocation)) =
            &mut self.arena.models[mi].original_ipol_set
        else {
            return Err(ModelError::UnsupportedActiveModelController(self.model).into());
        };
        if allocation.tick_interrupted {
            return Err(ModelAnimationTickError::Interrupted);
        }
        let (state, view) = allocation
            .controller
            .borrow_tick_parts()
            .map_err(ModelAnimationTickError::Controller)?;
        let mut backend = OwnedInterpolatorTick {
            view,
            graph: &mut self.arena.graph,
            animation_sets: &self.arena.animation_sets,
            failure: None,
            pose_written: false,
            allow_multi_slot_blend: self.allow_multi_slot_blend,
        };
        // This is the actual stored InterpolatorSet. It remains in place and
        // callbacks receive that same mutable state, including reached clocks.
        let result = state.tick(&mut backend, delta);
        self.pose_written |= backend.pose_written;
        if let Some(error) = backend.failure {
            return Err(error);
        }
        result.map_err(ModelAnimationTickError::Interpolator)
    }
    fn update_current_model(&mut self) -> Result<(), Self::Error> {
        // Actual live frame-kind dispatch replaces a native vtable read. No
        // copied ModelTickState or cached virtual-table projection is used.
        self.arena
            .update_frame(self.model.root())
            .map_err(Into::into)
    }
}

struct OwnedInterpolatorTick<'a> {
    view: ControllerEvaluationView<'a>,
    graph: &'a mut I3dFrameGraph,
    animation_sets: &'a crate::animation_set_store::AnimationSetArena,
    failure: Option<ModelAnimationTickError>,
    pose_written: bool,
    allow_multi_slot_blend: bool,
}
impl OwnedInterpolatorTick<'_> {
    fn unsupported(
        evaluator: EvaluatorId,
        slot: usize,
        feature: &'static str,
    ) -> ModelAnimationTickError {
        ModelAnimationTickError::Unsupported {
            evaluator: Some(evaluator),
            slot: Some(slot),
            feature,
        }
    }
    fn sample_slot_position(
        &self,
        id: EvaluatorId,
        slot_index: usize,
        track_index: usize,
        time: u32,
    ) -> Result<[f32; 3], ModelAnimationTickError> {
        if let Some(key) = self.view.driver_animation(slot_index) {
            let owner = self.animation_sets.get(key).map_err(|_| {
                ModelAnimationTickError::Interpolator(TickError::MissingAnimationSet {
                    slot: slot_index,
                })
            })?;
            let anim = owner
                .anims()
                .and_then(|anims| anims.get(track_index))
                .ok_or_else(|| Self::unsupported(id, slot_index, "bound track unavailable"))?;
            let (times, values) = anim
                .position_keys()
                .ok_or_else(|| Self::unsupported(id, slot_index, "position channel unavailable"))?;
            lhr_assets::animation::sample_position_keys(times, &values, time).map_err(|error| {
                ModelAnimationTickError::Sampling {
                    evaluator: id,
                    slot: slot_index,
                    message: error.to_string(),
                }
            })
        } else {
            let resource = self.view.live_animation(slot_index).ok_or(
                ModelAnimationTickError::Interpolator(TickError::MissingAnimationSet {
                    slot: slot_index,
                }),
            )?;
            let track = resource
                .source()
                .tracks
                .get(track_index)
                .ok_or_else(|| Self::unsupported(id, slot_index, "bound track unavailable"))?;
            track
                .position
                .as_ref()
                .ok_or_else(|| Self::unsupported(id, slot_index, "position channel unavailable"))?
                .sample_position_channel(time)
                .map_err(|error| ModelAnimationTickError::Sampling {
                    evaluator: id,
                    slot: slot_index,
                    message: error.to_string(),
                })
        }
    }
    fn sample_slot_rotation(
        &self,
        id: EvaluatorId,
        slot_index: usize,
        track_index: usize,
        time: u32,
    ) -> Result<crate::native_transform::SQuat, ModelAnimationTickError> {
        if let Some(key) = self.view.driver_animation(slot_index) {
            let owner = self.animation_sets.get(key).map_err(|_| {
                ModelAnimationTickError::Interpolator(TickError::MissingAnimationSet {
                    slot: slot_index,
                })
            })?;
            let anim = owner
                .anims()
                .and_then(|anims| anims.get(track_index))
                .ok_or_else(|| Self::unsupported(id, slot_index, "bound track unavailable"))?;
            let (times, values) = anim
                .rotation_keys()
                .ok_or_else(|| Self::unsupported(id, slot_index, "rotation channel unavailable"))?;
            crate::rotation_animation::sample_rotation_keys(times, &values, time).map_err(|error| {
                ModelAnimationTickError::Sampling {
                    evaluator: id,
                    slot: slot_index,
                    message: format!("{error:?}"),
                }
            })
        } else {
            let resource = self.view.live_animation(slot_index).ok_or(
                ModelAnimationTickError::Interpolator(TickError::MissingAnimationSet {
                    slot: slot_index,
                }),
            )?;
            let track = resource
                .source()
                .tracks
                .get(track_index)
                .ok_or_else(|| Self::unsupported(id, slot_index, "bound track unavailable"))?;
            sample_rotation_channel(
                track.rotation.as_ref().ok_or_else(|| {
                    Self::unsupported(id, slot_index, "rotation channel unavailable")
                })?,
                time,
            )
            .map_err(|error| ModelAnimationTickError::Sampling {
                evaluator: id,
                slot: slot_index,
                message: format!("{error:?}"),
            })
        }
    }
    fn sample_slot_scale(
        &self,
        id: EvaluatorId,
        slot_index: usize,
        track_index: usize,
        time: u32,
    ) -> Result<[f32; 3], ModelAnimationTickError> {
        if let Some(key) = self.view.driver_animation(slot_index) {
            let owner = self.animation_sets.get(key).map_err(|_| {
                ModelAnimationTickError::Interpolator(TickError::MissingAnimationSet {
                    slot: slot_index,
                })
            })?;
            let anim = owner
                .anims()
                .and_then(|anims| anims.get(track_index))
                .ok_or_else(|| Self::unsupported(id, slot_index, "bound track unavailable"))?;
            let (times, values) = anim
                .scale_keys()
                .ok_or_else(|| Self::unsupported(id, slot_index, "scale channel unavailable"))?;
            lhr_assets::animation::sample_scale_keys(times, &values, time).map_err(|error| {
                ModelAnimationTickError::Sampling {
                    evaluator: id,
                    slot: slot_index,
                    message: error.to_string(),
                }
            })
        } else {
            let resource = self.view.live_animation(slot_index).ok_or(
                ModelAnimationTickError::Interpolator(TickError::MissingAnimationSet {
                    slot: slot_index,
                }),
            )?;
            let track = resource
                .source()
                .tracks
                .get(track_index)
                .ok_or_else(|| Self::unsupported(id, slot_index, "bound track unavailable"))?;
            track
                .scale
                .as_ref()
                .ok_or_else(|| Self::unsupported(id, slot_index, "scale channel unavailable"))?
                .sample_scale_channel(time)
                .map_err(|error| ModelAnimationTickError::Sampling {
                    evaluator: id,
                    slot: slot_index,
                    message: error.to_string(),
                })
        }
    }
    fn evaluate_frame(
        &mut self,
        set: &InterpolatorSet,
        id: EvaluatorId,
    ) -> Result<(), ModelAnimationTickError> {
        let evaluator = self
            .view
            .evaluator(id)
            .ok_or(ModelAnimationTickError::Interpolator(
                TickError::MissingEvaluator(id),
            ))?;
        let mut position = None;
        let mut rotation = None;
        let mut scale = None;
        if !self.allow_multi_slot_blend {
            let mut contributor = None;
            // The original helper is channel-major: position slots, rotation slots,
            // scale slots, pose, destination writes, then note dispatch. Numeric
            // sampling is preflighted within this evaluator; no native arithmetic
            // exception-prefix claim is made outside the verified sampler domain.
            for channel in [2u16, 4, 8] {
                for slot_index in 0..8 {
                    let binding = evaluator.bindings[slot_index];
                    let slot = &set.slots[slot_index];
                    if binding.flags & channel == 0 || !slot.enabled {
                        continue;
                    }
                    // Native ordered comparisons skip nonpositive weights; NaNs
                    // reach the sampling branch and are explicitly unadmitted.
                    if slot.weight <= 0. {
                        continue;
                    }
                    if slot.weight.to_bits() != 1f32.to_bits() {
                        return Err(Self::unsupported(id, slot_index, "non-unit slot weight"));
                    }
                    if contributor.is_some_and(|previous| previous != slot_index) {
                        return Err(Self::unsupported(
                            id,
                            slot_index,
                            "multiple contributing slots",
                        ));
                    }
                    contributor = Some(slot_index);
                    let time = u32::try_from(slot.current).map_err(|_| {
                        Self::unsupported(id, slot_index, "negative evaluator time")
                    })?;
                    if channel == 2 {
                        position = Some(self.sample_slot_position(
                            id,
                            slot_index,
                            binding.track_index,
                            time,
                        )?);
                    } else if channel == 4 {
                        rotation = Some(self.sample_slot_rotation(
                            id,
                            slot_index,
                            binding.track_index,
                            time,
                        )?);
                    } else {
                        scale = Some(self.sample_slot_scale(
                            id,
                            slot_index,
                            binding.track_index,
                            time,
                        )?);
                    }
                }
            }
        } else {
            // Multi-slot cross-fade blending: blend all enabled slots with
            // finite positive weight per channel (2 = position, 4 = rotation,
            // 8 = scale).
            let mut pos_acc = [0.0f32; 3];
            let mut pos_weight = 0.0f32;
            let mut pos_first = None;
            let mut pos_count = 0usize;
            for slot_index in 0..8 {
                let binding = evaluator.bindings[slot_index];
                let slot = &set.slots[slot_index];
                if binding.flags & 2 == 0
                    || !slot.enabled
                    || !slot.weight.is_finite()
                    || slot.weight <= 0.0
                {
                    continue;
                }
                let time = u32::try_from(slot.current)
                    .map_err(|_| Self::unsupported(id, slot_index, "negative evaluator time"))?;
                let sample =
                    self.sample_slot_position(id, slot_index, binding.track_index, time)?;
                if pos_first.is_none() {
                    pos_first = Some(sample);
                }
                let w = slot.weight;
                for (acc, &component) in pos_acc.iter_mut().zip(&sample) {
                    *acc += component * w;
                }
                pos_weight += w;
                pos_count += 1;
            }
            if pos_count == 1 {
                position = pos_first;
            } else if pos_count > 1 && pos_weight.is_finite() && pos_weight > 0.0 {
                position = Some([
                    pos_acc[0] / pos_weight,
                    pos_acc[1] / pos_weight,
                    pos_acc[2] / pos_weight,
                ]);
            } else if pos_count > 1 {
                position = pos_first;
            }

            let mut rot_acc = [0.0f32; 4];
            let mut rot_first: Option<crate::native_transform::SQuat> = None;
            let mut rot_count = 0usize;
            for slot_index in 0..8 {
                let binding = evaluator.bindings[slot_index];
                let slot = &set.slots[slot_index];
                if binding.flags & 4 == 0
                    || !slot.enabled
                    || !slot.weight.is_finite()
                    || slot.weight <= 0.0
                {
                    continue;
                }
                let time = u32::try_from(slot.current)
                    .map_err(|_| Self::unsupported(id, slot_index, "negative evaluator time"))?;
                let sample =
                    self.sample_slot_rotation(id, slot_index, binding.track_index, time)?;
                let w = slot.weight;
                if rot_first.is_none() {
                    rot_first = Some(sample);
                    for (acc, &component) in rot_acc.iter_mut().zip(&sample.wxyz) {
                        *acc = component * w;
                    }
                } else {
                    let dot = rot_acc[0] * sample.wxyz[0]
                        + rot_acc[1] * sample.wxyz[1]
                        + rot_acc[2] * sample.wxyz[2]
                        + rot_acc[3] * sample.wxyz[3];
                    let signed_w = if dot < 0.0 { -w } else { w };
                    for (acc, &component) in rot_acc.iter_mut().zip(&sample.wxyz) {
                        *acc += component * signed_w;
                    }
                }
                rot_count += 1;
            }
            if rot_count == 1 {
                rotation = rot_first;
            } else if let Some(first) = rot_first {
                let len_sq = rot_acc[0] * rot_acc[0]
                    + rot_acc[1] * rot_acc[1]
                    + rot_acc[2] * rot_acc[2]
                    + rot_acc[3] * rot_acc[3];
                if len_sq.is_finite() && len_sq > 1e-12 {
                    let inv_len = 1.0 / len_sq.sqrt();
                    let wxyz = rot_acc.map(|component| {
                        let normalized = component * inv_len;
                        if normalized.abs() < 1e-12 {
                            0.0
                        } else {
                            normalized
                        }
                    });
                    rotation = Some(crate::native_transform::SQuat { wxyz });
                } else {
                    rotation = Some(first);
                }
            }

            let mut scale_acc = [0.0f32; 3];
            let mut scale_weight = 0.0f32;
            let mut scale_first = None;
            let mut scale_count = 0usize;
            for slot_index in 0..8 {
                let binding = evaluator.bindings[slot_index];
                let slot = &set.slots[slot_index];
                if binding.flags & 8 == 0
                    || !slot.enabled
                    || !slot.weight.is_finite()
                    || slot.weight <= 0.0
                {
                    continue;
                }
                let time = u32::try_from(slot.current)
                    .map_err(|_| Self::unsupported(id, slot_index, "negative evaluator time"))?;
                let sample = self.sample_slot_scale(id, slot_index, binding.track_index, time)?;
                if scale_first.is_none() {
                    scale_first = Some(sample);
                }
                let w = slot.weight;
                for (acc, &component) in scale_acc.iter_mut().zip(&sample) {
                    *acc += component * w;
                }
                scale_weight += w;
                scale_count += 1;
            }
            if scale_count == 1 {
                scale = scale_first;
            } else if scale_count > 1 && scale_weight.is_finite() && scale_weight > 0.0 {
                scale = Some([
                    scale_acc[0] / scale_weight,
                    scale_acc[1] / scale_weight,
                    scale_acc[2] / scale_weight,
                ]);
            } else if scale_count > 1 {
                scale = scale_first;
            }
        }
        let destination = evaluator.destination;
        if let Some(position) = position {
            let unlocked = self
                .graph
                .state(destination)
                .map_err(ModelError::from)?
                .flags
                & 0x80
                == 0;
            self.graph
                .assign_position(destination, position)
                .map_err(ModelError::from)?;
            self.pose_written |= unlocked;
        }
        if let Some(rotation) = rotation {
            self.graph
                .apply_evaluated_rotation(destination, rotation)
                .map_err(ModelError::from)?;
            self.pose_written = true;
        }
        if let Some(scale) = scale {
            // Evaluate1001db7f stores scale before the guarded quaternion
            // dependency and uses exactly this original frame operation.
            self.pose_written = true;
            self.graph
                .assign_scale(destination, scale)
                .map_err(ModelError::from)?;
        }
        let frame_flags = self
            .graph
            .state(destination)
            .map_err(ModelError::from)?
            .flags;
        if frame_flags & 0x1200 != 0 {
            for slot_index in 0..8 {
                if set.slots[slot_index].enabled && evaluator.bindings[slot_index].flags & 0x30 != 0
                {
                    return Err(Self::unsupported(
                        id,
                        slot_index,
                        "note callback/resource owner",
                    ));
                }
            }
        }
        Ok(())
    }
}
impl InterpolatorBackend for OwnedInterpolatorTick<'_> {
    fn evaluator_at(
        &self,
        allocation: AllocationId,
        index: usize,
    ) -> Result<EvaluatorId, TickError> {
        self.view
            .evaluator_at(allocation, index)
            .ok_or(TickError::InvalidEvaluatorStorage { allocation, index })
    }
    fn evaluate(
        &mut self,
        set: &mut InterpolatorSet,
        evaluator: EvaluatorId,
    ) -> Result<(), TickError> {
        if let Err(error) = self.evaluate_frame(set, evaluator) {
            self.failure = Some(error);
            return Err(TickError::MissingEvaluator(evaluator));
        }
        Ok(())
    }
    fn boundary_destination(&self, evaluator: EvaluatorId) -> Result<Option<FrameId>, TickError> {
        let evaluator = self
            .view
            .evaluator(evaluator)
            .ok_or(TickError::MissingEvaluator(evaluator))?;
        let frame = FrameId(evaluator.destination.0);
        let flags = self
            .graph
            .state(evaluator.destination)
            .map_err(|_| TickError::MissingFrame(frame))?
            .flags;
        Ok((flags & 0x800 != 0).then_some(frame))
    }
    fn notify_boundary(
        &mut self,
        _: &mut InterpolatorSet,
        frame: FrameId,
        slot: usize,
    ) -> Result<(), TickError> {
        self.failure = Some(ModelAnimationTickError::Unsupported {
            evaluator: None,
            slot: Some(slot),
            feature: "animation boundary callback owner",
        });
        Err(TickError::MissingFrame(frame))
    }
    fn duration(&mut self, _: &mut InterpolatorSet, id: AnimSetId) -> Result<i32, TickError> {
        if let Some(key) = crate::animation_set_store::AnimationSetKey::from_anim_set_id(id) {
            return self
                .animation_sets
                .get(key)
                .map(|owner| owner.end_time_ms())
                .map_err(|_| TickError::MissingDuration(id));
        }
        // end_frame is u16 and duration=end_frame*40, so this conversion is exact.
        self.view
            .live_resource(id)
            .map(|resource| resource.source().duration_ms() as i32)
            .ok_or(TickError::MissingDuration(id))
    }
}

impl ModelArena {
    fn tick_model_animation_inner(
        &mut self,
        model: ModelKey,
        delta: i32,
        allow_multi_slot_blend: bool,
    ) -> Result<bool, ModelAnimationTickError> {
        let mi = self.model_index(model)?;
        if self.models[mi].closing {
            return Err(ModelError::CloseIncomplete(model).into());
        }
        let mut owner = OwnedModelTick {
            arena: self,
            model,
            pose_written: false,
            allow_multi_slot_blend,
        };
        let result = tick_live_model(&mut owner, delta);
        if result.is_err() {
            if let Some(OriginalModelController::Owned(allocation)) =
                &mut owner.arena.models[mi].original_ipol_set
            {
                allocation.tick_interrupted = true;
            }
            if owner.pose_written {
                owner.arena.interrupt_owned_model_animation_pose(model)?;
            }
        }
        result
    }

    /// Explicit native model Tick ordering on its actual owned controller.
    /// Returns whether the nonnull/nonempty entry guard admitted the body.
    /// This does not select an animation or schedule a scene/game update.
    pub fn tick_original_model_animation(
        &mut self,
        model: ModelKey,
        delta: i32,
    ) -> Result<bool, ModelAnimationTickError> {
        self.tick_model_animation_inner(model, delta, false)
    }

    /// Multi-slot cross-fade blended skeletal animation tick on the model's
    /// actual owned controller. Mirrors [`Self::tick_original_model_animation`]
    /// while admitting weighted blending across multiple active slots per
    /// channel (weighted average for position/scale, shortest-arc weighted
    /// quaternion NLERP for rotation).
    pub fn tick_blended_model_animation(
        &mut self,
        model: ModelKey,
        delta: i32,
    ) -> Result<bool, ModelAnimationTickError> {
        self.tick_model_animation_inner(model, delta, true)
    }
}

impl LiveModelTimesOwner for OwnedModelTick<'_> {
    type Error = ModelAnimationTickError;
    fn active_controller_present(&self) -> Result<bool, Self::Error> {
        Ok(self.arena.original_model_controller(self.model)?.is_some())
    }
    fn tick_current_controller_with_times(&mut self, times: [i32; 8]) -> Result<(), Self::Error> {
        // Same borrowed-state shape as the broadcast path; only the clock
        // application differs (contract-assisted InterpolatorSet helper).
        let mi = self.arena.model_index(self.model)?;
        let Some(OriginalModelController::Owned(allocation)) =
            &mut self.arena.models[mi].original_ipol_set
        else {
            return Err(ModelError::UnsupportedActiveModelController(self.model).into());
        };
        if allocation.tick_interrupted {
            return Err(ModelAnimationTickError::Interrupted);
        }
        let (state, view) = allocation
            .controller
            .borrow_tick_parts()
            .map_err(ModelAnimationTickError::Controller)?;
        let mut backend = OwnedInterpolatorTick {
            view,
            graph: &mut self.arena.graph,
            animation_sets: &self.arena.animation_sets,
            failure: None,
            pose_written: false,
            allow_multi_slot_blend: self.allow_multi_slot_blend,
        };
        let result = state.tick_with_times(&mut backend, times);
        self.pose_written |= backend.pose_written;
        if let Some(error) = backend.failure {
            return Err(error);
        }
        result.map_err(ModelAnimationTickError::Interpolator)
    }
    fn update_current_model(&mut self) -> Result<(), Self::Error> {
        self.arena
            .update_frame(self.model.root())
            .map_err(Into::into)
    }
}

impl ModelArena {
    /// Explicit native model Tick(times) ordering on its actual owned
    /// controller (LS3DF RVA 0x34040, differential wrapper). Returns whether
    /// the null-only entry guard admitted the body. Interrupted-state and
    /// pose handling mirror tick_original_model_animation.
    pub fn tick_original_model_animation_with_times(
        &mut self,
        model: ModelKey,
        times: [i32; 8],
    ) -> Result<bool, ModelAnimationTickError> {
        let mi = self.model_index(model)?;
        if self.models[mi].closing {
            return Err(ModelError::CloseIncomplete(model).into());
        }
        let mut owner = OwnedModelTick {
            arena: self,
            model,
            pose_written: false,
            allow_multi_slot_blend: false,
        };
        let result = tick_live_model_with_times(&mut owner, times);
        if result.is_err() {
            if let Some(OriginalModelController::Owned(allocation)) =
                &mut owner.arena.models[mi].original_ipol_set
            {
                allocation.tick_interrupted = true;
            }
            if owner.pose_written {
                owner.arena.interrupt_owned_model_animation_pose(model)?;
            }
        }
        result
    }

    /// ResetAllPoses, LS3DF RVA 0x34070 (contract: no Ghidra body,
    /// LAB_10034070 + 32 guard/call bytes only; reference
    /// I3d_model.cpp:446-450). Null-only guard: no controller -> Ok(false)
    /// with no effects. Otherwise clears the controller pose projection and
    /// reports admission. Closing models are rejected like the other
    /// original-controller entries (host boundary; native has no such flag).
    pub fn reset_all_model_poses(&mut self, model: ModelKey) -> Result<bool, ModelError> {
        let mi = self.model_index(model)?;
        if self.models[mi].closing {
            return Err(ModelError::CloseIncomplete(model));
        }
        match &mut self.models[mi].original_ipol_set {
            None => Ok(false),
            Some(OriginalModelController::Owned(allocation)) => {
                // Each word goes through SetPose(NULL): released, not dropped.
                allocation.controller.reset_all_poses_seam(&mut self.poses);
                Ok(true)
            }
            Some(OriginalModelController::External(_)) => {
                Err(ModelError::UnsupportedActiveModelController(model))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use lhr_assets::{
        animation::{AnimationSet, AnimationTrack},
        Model,
    };
    use std::sync::Arc;

    #[derive(Default)]
    struct Factory {
        dirty: bool,
        null: bool,
        interrupt_handler: bool,
        fail_evaluator_after: Option<usize>,
        test_callback: Option<TestResourceCallback>,
        calls: usize,
        failures: Vec<ModelControllerAllocationFailure>,
    }
    impl ModelControllerFactory for Factory {
        type Error = &'static str;
        fn allocate(
            &mut self,
            owner: ModelAnimationDestination,
        ) -> Result<Option<ModelControllerAllocation>, Self::Error> {
            self.calls += 1;
            if self.null {
                return Ok(None);
            }
            let mut allocation = ModelControllerAllocation::new(owner, self.dirty);
            allocation.fail_evaluator_after = self.fail_evaluator_after;
            allocation.test_callback = self.test_callback.take();
            Ok(Some(allocation))
        }
        fn allocation_failed(
            &mut self,
            failure: ModelControllerAllocationFailure,
        ) -> Result<(), Self::Error> {
            self.failures.push(failure);
            if self.interrupt_handler {
                return Err("error handler interrupted");
            }
            Ok(())
        }
    }
    fn parsed(names: &[&[u8]]) -> Arc<Model> {
        Arc::new(Model {
            materials: vec![],
            frames: names
                .iter()
                .map(|name| {
                    let mut frame = crate::model_loading::tests::frame(6, None, [0.; 3]);
                    frame.name = String::from_utf8_lossy(name).into_owned();
                    frame.name_bytes = name.to_vec();
                    frame
                })
                .collect(),
        })
    }
    fn resource(names: &[&[u8]], mode: i32) -> LiveAnimationResource {
        LiveAnimationResource::new(
            Arc::new(AnimationSet {
                timestamp: [0; 8],
                end_frame: 10,
                tracks: names
                    .iter()
                    .map(|name| AnimationTrack {
                        name: name.to_vec(),
                        flags: 2,
                        reserved: 0,
                        rotation: None,
                        position: None,
                        scale: None,
                    })
                    .collect(),
            }),
            mode,
        )
        .unwrap()
    }
    fn moving_source(records: &[(&[u8], u16)]) -> Arc<AnimationSet> {
        let mut payload = vec![0; 4 + records.len() * 8];
        payload[..2].copy_from_slice(&(records.len() as u16).to_le_bytes());
        payload[2..4].copy_from_slice(&10u16.to_le_bytes());
        for (index, (name, flags)) in records.iter().enumerate() {
            let offset = payload.len() as u32;
            payload[4 + index * 8..8 + index * 8].copy_from_slice(&offset.to_le_bytes());
            payload.extend_from_slice(name);
            payload.push(0);
            let offset = payload.len() as u32;
            payload[8 + index * 8..12 + index * 8].copy_from_slice(&offset.to_le_bytes());
            payload.extend(flags.to_le_bytes());
            payload.extend(0u16.to_le_bytes());
            for channel in [4, 2, 8] {
                if flags & channel == 0 {
                    continue;
                }
                payload.extend(2u16.to_le_bytes());
                payload.extend(0u16.to_le_bytes());
                payload.extend(10u16.to_le_bytes());
                payload.extend(0u16.to_le_bytes());
                let values: Vec<f32> = match channel {
                    4 => vec![1., 0., 0., 0., 1., 0.001, 0., 0.],
                    2 => vec![0., 0., 0., 10., 0., 0.],
                    _ => vec![1., 1., 1., 2., 2., 2.],
                };
                for value in values {
                    payload.extend(value.to_le_bytes());
                }
            }
        }
        let mut bytes = b"5DS\0".to_vec();
        bytes.extend(20u16.to_le_bytes());
        bytes.extend([0; 8]);
        bytes.extend((payload.len() as u32).to_le_bytes());
        bytes.extend(payload);
        Arc::new(lhr_assets::animation::parse_5ds(&bytes).unwrap())
    }
    fn moving(records: &[(&[u8], u16)]) -> LiveAnimationResource {
        LiveAnimationResource::new(moving_source(records), 2).unwrap()
    }
    struct SkinFixture {
        directory: std::path::PathBuf,
        arena: ModelArena,
        model: ModelKey,
        keys: Vec<FrameKey>,
        source: Arc<Model>,
    }
    fn skin_fixture() -> SkinFixture {
        let mut source = crate::model_loading::tests::skinned_source();
        for (index, name) in [(1, b"first".as_slice()), (2, b"second".as_slice())] {
            let frame = &mut Arc::make_mut(&mut source).frames[index];
            frame.name = String::from_utf8_lossy(name).into_owned();
            frame.name_bytes = name.to_vec();
        }
        let directory = std::env::temp_dir().join(format!(
            "lhr-owned-animation-tick-{}-{}",
            std::process::id(),
            crate::frame_lookup::incarnation()
        ));
        std::fs::create_dir_all(&directory).unwrap();
        let installation = lhr_assets::Installation::open(&directory).unwrap();
        let mut arena = ModelArena::default();
        let (model, keys) = load(&mut arena, Arc::clone(&source));
        arena
            .load_plain_visual_resources(model, &installation)
            .unwrap();
        SkinFixture {
            directory,
            arena,
            model,
            keys,
            source,
        }
    }
    fn load(arena: &mut ModelArena, source: Arc<Model>) -> (ModelKey, Vec<FrameKey>) {
        let model = arena.create_model().unwrap();
        let content = arena.load_parsed_into_model(model, source).unwrap();
        (model, content.frames().to_vec())
    }

    #[test]
    fn null_source_still_lazily_publishes_owner_and_preserves_allocator_dirty() {
        for dirty in [false, true] {
            let mut arena = ModelArena::default();
            let model = arena.create_model().unwrap();
            let mut factory = Factory {
                dirty,
                ..Factory::default()
            };
            let baseline_bytes = arena.storage_bytes().unwrap();
            assert!(arena.original_model_controller(model).unwrap().is_none());
            assert_eq!(
                arena
                    .set_original_model_animation(model, None, 0, 1., 0, &mut factory)
                    .unwrap(),
                0
            );
            let controller = arena.original_model_controller(model).unwrap().unwrap();
            assert_eq!(controller.state().dirty, dirty);
            assert_eq!(controller.owner(), model.root());
            assert_eq!(controller.state().evaluators.count, 0);
            assert!(arena.storage_bytes().unwrap() > baseline_bytes);
            arena
                .set_original_model_animation(model, None, 7, 1., 0, &mut factory)
                .unwrap();
            assert_eq!(factory.calls, 1);
            assert!(factory.failures.is_empty());
            assert!(matches!(
                arena.set_original_model_animation(model, None, 8, 1., 0, &mut factory),
                Err(ModelAnimationCallError::SlotOutsideDomain)
            ));
            assert_eq!(factory.calls, 1);
            arena.close(model).unwrap();
            assert!(arena.original_model_controller(model).unwrap().is_none());
            assert_eq!(arena.storage_bytes().unwrap(), baseline_bytes);
        }
    }

    #[test]
    fn null_allocation_reports_native_arguments_and_preserves_handler_interruption() {
        let mut arena = ModelArena::default();
        let model = arena.create_model().unwrap();
        let mut factory = Factory {
            null: true,
            ..Factory::default()
        };
        assert_eq!(
            arena
                .set_original_model_animation(model, None, 0, 1., 0, &mut factory)
                .unwrap(),
            ANIMATION_OUT_OF_MEMORY
        );
        assert!(arena.original_model_controller(model).unwrap().is_none());
        assert_eq!(
            factory.failures,
            vec![ModelControllerAllocationFailure {
                hresult: ANIMATION_OUT_OF_MEMORY,
                severity: 3,
                context: None
            }]
        );
        factory.interrupt_handler = true;
        assert!(matches!(
            arena.set_original_model_animation(model, None, 0, 1., 0, &mut factory),
            Err(ModelAnimationCallError::Factory(
                "error handler interrupted"
            ))
        ));
        assert_eq!(factory.calls, 2);
        assert_eq!(factory.failures.len(), 2);
        assert!(arena.original_model_controller(model).unwrap().is_none());
    }

    #[test]
    fn actual_membership_original_names_and_null_names_drive_binding() {
        let source = parsed(&[b"same", b"same"]);
        let mut arena = ModelArena::default();
        let (model, keys) = load(&mut arena, Arc::clone(&source));
        arena
            .set_frame_model_name(keys[0], b"renamed.full")
            .unwrap();
        let mut factory = Factory::default();
        let animation = resource(&[b"same"], 2);
        arena
            .set_original_model_animation(model, Some(&animation), 0, 1., 0, &mut factory)
            .unwrap();
        let controller = arena.original_model_controller(model).unwrap().unwrap();
        assert_eq!(
            controller
                .evaluator(controller.active_evaluators()[0])
                .unwrap()
                .destination,
            keys[0]
        );
        assert_eq!(
            arena.frame(keys[0]).unwrap().name_bytes,
            b"renamed.full.same"
        );
        assert_eq!(source.frames[0].name_bytes, b"same");
        // Actual membership order, independent of parsed source order.
        let mi = arena.model_index(model).unwrap();
        arena.models[mi].frames.swap(0, 1);
        arena
            .set_original_model_animation(model, Some(&animation), 1, 1., 0, &mut factory)
            .unwrap();
        let controller = arena.original_model_controller(model).unwrap().unwrap();
        assert_eq!(
            controller
                .evaluator(controller.active_evaluators()[1])
                .unwrap()
                .destination,
            keys[1]
        );
        assert_eq!(factory.calls, 1);
        // A null original name compares as the native empty string; changed
        // parsed backing cannot supply a different name for this live frame.
        arena.clear_original_model_animation(model).unwrap();
        let fi = arena.frame_index(keys[1]).unwrap();
        arena.frames[fi].original_name_bytes = None;
        let empty = resource(&[b""], 1);
        arena
            .set_original_model_animation(model, Some(&empty), 0, 1., 0, &mut factory)
            .unwrap();
        let controller = arena.original_model_controller(model).unwrap().unwrap();
        assert_eq!(
            controller
                .evaluator(controller.active_evaluators()[0])
                .unwrap()
                .destination,
            keys[1]
        );
        arena.close(model).unwrap();
    }

    #[test]
    fn delegate_failure_keeps_published_controller_resource_and_retryable_prefix() {
        let mut arena = ModelArena::default();
        let (model, keys) = load(&mut arena, parsed(&[b"first", b"second", b"last"]));
        let animation = resource(&[b"first", b"second", b"last"], 9);
        let mut factory = Factory {
            fail_evaluator_after: Some(1),
            dirty: false,
            ..Factory::default()
        };
        assert_eq!(
            arena
                .set_original_model_animation(model, Some(&animation), 0, 4., 0, &mut factory)
                .unwrap(),
            ANIMATION_OUT_OF_MEMORY
        );
        let controller = arena.original_model_controller(model).unwrap().unwrap();
        let slot = controller.state().slots[0];
        assert_eq!(
            (
                slot.current,
                slot.previous,
                slot.weight,
                slot.mode,
                slot.enabled
            ),
            (0, -40, 4., 9, true)
        );
        assert!(!controller.state().dirty);
        assert_eq!(controller.animation_id(0), Some(animation.id()));
        assert_eq!(controller.state().evaluators.count, 1);
        assert!(
            matches!(crate::model_loading::SharedAnimationModel::borrow(&mut arena, model), Err(ModelError::UnsupportedActiveModelController(key)) if key == model)
        );
        assert_ne!(arena.state(keys[0]).unwrap().flags & 0x1000_0000, 0);
        assert_eq!(arena.state(keys[1]).unwrap().flags & 0x1000_0000, 0);
        assert_eq!(arena.state(keys[2]).unwrap().flags & 0x1000_0000, 0);
        assert!(factory.failures.is_empty());
        // Retry through the same authoritative owner; no lazy reallocation.
        arena
            .set_original_model_animation(model, Some(&animation), 0, 1., 0, &mut factory)
            .unwrap();
        assert_eq!(factory.calls, 1);
        assert!(
            arena
                .original_model_controller(model)
                .unwrap()
                .unwrap()
                .state()
                .dirty
        );
        assert_ne!(arena.state(keys[0]).unwrap().flags & 0x1000_0000, 0);
        assert_eq!(
            arena
                .original_model_controller(model)
                .unwrap()
                .unwrap()
                .state()
                .evaluators
                .count,
            3
        );
        arena.close(model).unwrap();
    }

    #[test]
    fn controls_shared_resources_clear_and_close_use_the_same_actual_owner() {
        let mut arena = ModelArena::default();
        let source = parsed(&[b"matched"]);
        let (first, _) = load(&mut arena, Arc::clone(&source));
        let (second, _) = load(&mut arena, source);
        let animation = resource(&[b"matched"], 2);
        let weak = Arc::downgrade(animation.source());
        let mut factory = Factory::default();
        assert_eq!(arena.original_model_animation_time(first, 0).unwrap(), 0);
        arena
            .set_original_model_animation_time(first, 0, 99)
            .unwrap();
        assert!(arena.original_model_controller(first).unwrap().is_none());
        for model in [first, second] {
            arena
                .set_original_model_animation(model, Some(&animation), 0, 1., 0, &mut factory)
                .unwrap();
        }
        arena
            .set_original_model_animation_time(first, 0, -5)
            .unwrap();
        arena.stop_original_model_animation(first, 0).unwrap();
        assert_eq!(arena.original_model_animation_time(first, 0).unwrap(), -5);
        assert_eq!(arena.original_model_animation_time(second, 0).unwrap(), 0);
        arena.start_original_model_animation(first, 0).unwrap();
        arena
            .set_original_model_animation_blend(first, 0, -0.)
            .unwrap();
        assert_eq!(
            arena
                .original_model_animation_blend(first, 0)
                .unwrap()
                .to_bits(),
            (-0f32).to_bits()
        );
        animation.set_default_mode(6);
        arena
            .set_original_model_animation(first, Some(&animation), 0, 1., 0, &mut factory)
            .unwrap();
        assert_eq!(arena.original_model_animation_options(first, 0).unwrap(), 6);
        assert_eq!(
            arena.original_model_animation_options(second, 0).unwrap(),
            2
        );
        assert_eq!(
            arena.original_model_animation_set(first, 0).unwrap(),
            Some(animation.id())
        );
        let capacity = arena
            .original_model_controller(first)
            .unwrap()
            .unwrap()
            .evaluator_capacity();
        arena.clear_original_model_animation(first).unwrap();
        let controller = arena.original_model_controller(first).unwrap().unwrap();
        assert_eq!(controller.evaluator_capacity(), capacity);
        assert_eq!(controller.state().evaluators.count, 0);
        assert_eq!(arena.original_model_animation_set(first, 0).unwrap(), None);
        drop(animation);
        arena.close(first).unwrap();
        assert!(weak.upgrade().is_some());
        arena.close(second).unwrap();
        assert!(weak.upgrade().is_none());
    }

    #[test]
    fn close_releases_actual_controller_before_a_failed_member_destructor() {
        let mut frame = crate::model_loading::tests::frame(1, None, [0.; 3]);
        frame.name = "matched".into();
        frame.name_bytes = b"matched".to_vec();
        let mut arena = ModelArena::default();
        let (model, keys) = load(
            &mut arena,
            Arc::new(Model {
                materials: vec![],
                frames: vec![frame],
            }),
        );
        let animation = resource(&[b"matched"], 2);
        let weak = Arc::downgrade(animation.source());
        arena
            .set_original_model_animation(
                model,
                Some(&animation),
                0,
                1.,
                0,
                &mut Factory::default(),
            )
            .unwrap();
        drop(animation);
        assert!(arena.close(model).is_err());
        assert!(weak.upgrade().is_none());
        assert!(arena.original_model_controller(model).unwrap().is_none());
        let mut factory = Factory::default();
        assert!(matches!(
            arena.set_original_model_animation(model, None, 0, 1., 0, &mut factory),
            Err(ModelAnimationCallError::Model(ModelError::CloseIncomplete(
                _
            )))
        ));
        assert_eq!(factory.calls, 0);
        arena.retain(keys[0]).unwrap();
        arena.close(model).unwrap();
        assert!(arena.frame(keys[0]).is_ok());
    }

    #[test]
    fn live_binding_accepts_appended_members_and_rejects_a_foreign_factory_owner() {
        let mut arena = ModelArena::default();
        let (first, _) = load(&mut arena, parsed(&[b"base"]));
        let (second, keys) = load(&mut arena, parsed(&[b"external"]));
        arena.retain(keys[0]).unwrap();
        arena.delete_frame(second, keys[0]).unwrap();
        arena.add_frame(first, keys[0]).unwrap();
        arena.release(keys[0]).unwrap();
        let animation = resource(&[b"external"], 2);
        arena
            .set_original_model_animation(
                first,
                Some(&animation),
                0,
                1.,
                0,
                &mut Factory::default(),
            )
            .unwrap();
        let controller = arena.original_model_controller(first).unwrap().unwrap();
        assert_eq!(
            controller
                .evaluator(controller.active_evaluators()[0])
                .unwrap()
                .destination,
            keys[0]
        );
        assert_eq!(
            controller
                .evaluator(controller.active_evaluators()[0])
                .unwrap()
                .bindings[0]
                .frame_index,
            1
        );
        arena.close(first).unwrap();
        arena.close(second).unwrap();

        struct ForeignFactory(ModelAnimationDestination);
        impl ModelControllerFactory for ForeignFactory {
            type Error = Infallible;
            fn allocate(
                &mut self,
                _: ModelAnimationDestination,
            ) -> Result<Option<ModelControllerAllocation>, Infallible> {
                Ok(Some(ModelControllerAllocation::new(self.0, false)))
            }
            fn allocation_failed(
                &mut self,
                _: ModelControllerAllocationFailure,
            ) -> Result<(), Infallible> {
                panic!("host admission does not call native error handler")
            }
        }
        assert!(matches!(
            arena.set_original_model_animation(
                first,
                None,
                0,
                1.,
                0,
                &mut ForeignFactory(ModelAnimationDestination {
                    model: second,
                    reference: arena.lookup_reference(second.root())
                })
            ),
            Err(ModelAnimationCallError::ForeignControllerAllocation)
        ));
        assert!(arena.original_model_controller(first).unwrap().is_none());
        assert!(arena.original_model_controller(second).unwrap().is_none());
        let mut foreign = ModelArena::default();
        let foreign_model = foreign.create_model().unwrap();
        assert_eq!(first, foreign_model);
        let destination = ModelAnimationDestination {
            model: foreign_model,
            reference: foreign.lookup_reference(foreign_model.root()),
        };
        assert!(matches!(
            arena.set_original_model_animation(
                first,
                None,
                0,
                1.,
                0,
                &mut ForeignFactory(destination)
            ),
            Err(ModelAnimationCallError::ForeignControllerAllocation)
        ));
        assert!(arena.original_model_controller(first).unwrap().is_none());
    }

    #[test]
    fn actual_owner_rereads_callback_mutated_members_names_and_resource_mode() {
        let mut arena = ModelArena::default();
        let source = parsed(&[b"before", b"before"]);
        let (model, keys) = load(&mut arena, Arc::clone(&source));
        let animation = resource(&[b"one", b"two"], 2);
        let alias = animation.clone();
        let callback_keys = keys.clone();
        let mut allocations = 0;
        let mut factory = Factory {
            test_callback: Some(TestResourceCallback(Box::new(
                move |event, members, frames| {
                    let first = (callback_keys[0].0 - 1) as usize;
                    let second = (callback_keys[1].0 - 1) as usize;
                    if event == TestResourceEvent::Retain {
                        frames[first].original_name_bytes = Some(b"one".to_vec());
                        frames[first].name_bytes = b"one".to_vec();
                        alias.set_default_mode(7);
                    }
                    if event == TestResourceEvent::AllocateEvaluator {
                        allocations += 1;
                        if allocations == 1 {
                            frames[second].original_name_bytes = Some(b"two".to_vec());
                            frames[second].name_bytes = b"two".to_vec();
                            members.swap(0, 1);
                        }
                    }
                },
            ))),
            ..Factory::default()
        };
        arena
            .set_original_model_animation(model, Some(&animation), 0, 1., 0, &mut factory)
            .unwrap();
        let controller = arena.original_model_controller(model).unwrap().unwrap();
        assert_eq!(controller.anim_options(0), 7);
        let evaluators = controller.active_evaluators();
        assert_eq!(evaluators.len(), 2);
        assert_eq!(
            controller.evaluator(evaluators[0]).unwrap().destination,
            keys[0]
        );
        assert_eq!(
            controller.evaluator(evaluators[1]).unwrap().destination,
            keys[1]
        );
        assert_eq!(
            controller.evaluator(evaluators[1]).unwrap().bindings[0].frame_index,
            0
        );
        assert_eq!(arena.model(model).unwrap().frames, [keys[1], keys[0]]);
        assert_eq!(source.frames[0].name_bytes, b"before");
        assert_eq!(source.frames[1].name_bytes, b"before");
        arena.close(model).unwrap();
    }

    #[test]
    fn owned_tick_uses_actual_clock_endpoint_wrap_stop_and_bound_destination() {
        let mut arena = ModelArena::default();
        let (model, keys) = load(&mut arena, parsed(&[b"moving"]));
        let animation = moving(&[(b"moving", 2)]);
        arena
            .set_original_model_animation(
                model,
                Some(&animation),
                7,
                1.,
                0,
                &mut Factory::default(),
            )
            .unwrap();
        // Binding is already complete. Changing the current/local name cannot
        // redirect Tick to a newly resolved parsed or scene frame.
        let fi = arena.frame_index(keys[0]).unwrap();
        arena.frames[fi].original_name_bytes = Some(b"renamed".to_vec());
        assert!(arena.tick_original_model_animation(model, 0).unwrap());
        arena.tick_original_model_animation(model, 40).unwrap();
        assert_eq!(arena.state(keys[0]).unwrap().local.elements[12], 1.);
        arena
            .set_original_model_animation_time(model, 7, 360)
            .unwrap();
        arena.tick_original_model_animation(model, 40).unwrap();
        assert_eq!(arena.state(keys[0]).unwrap().local.elements[12], 10.);
        let slot = arena
            .original_model_controller(model)
            .unwrap()
            .unwrap()
            .state()
            .slots[7];
        assert_eq!((slot.current, slot.previous, slot.last_delta), (0, 400, 40));
        arena.tick_original_model_animation(model, 40).unwrap();
        assert_eq!(arena.state(keys[0]).unwrap().local.elements[12], 1.);
        arena.stop_original_model_animation(model, 7).unwrap();
        arena.tick_original_model_animation(model, 83).unwrap();
        assert_eq!(arena.original_model_animation_time(model, 7).unwrap(), 40);
        assert_eq!(arena.state(keys[0]).unwrap().local.elements[12], 1.);
        arena.start_original_model_animation(model, 7).unwrap();
        arena.tick_original_model_animation(model, 40).unwrap();
        assert_eq!(arena.state(keys[0]).unwrap().local.elements[12], 2.);
        arena.close(model).unwrap();
    }

    #[test]
    fn null_and_zero_evaluator_owners_skip_clock_and_root_update() {
        let mut arena = ModelArena::default();
        let (model, _) = load(&mut arena, parsed(&[b"present"]));
        arena
            .graph
            .assign_position(model.root(), [3., 0., 0.])
            .unwrap();
        let before = *arena.state(model.root()).unwrap();
        assert!(!arena.tick_original_model_animation(model, 40).unwrap());
        assert_eq!(*arena.state(model.root()).unwrap(), before);
        let unmatched = moving(&[(b"absent", 8)]);
        arena
            .set_original_model_animation(
                model,
                Some(&unmatched),
                0,
                1.,
                0,
                &mut Factory::default(),
            )
            .unwrap();
        assert!(!arena.tick_original_model_animation(model, 40).unwrap());
        assert_eq!(*arena.state(model.root()).unwrap(), before);
        let slot = arena
            .original_model_controller(model)
            .unwrap()
            .unwrap()
            .state()
            .slots[0];
        assert_eq!((slot.current, slot.previous, slot.last_delta), (0, -40, 0));
        assert!(slot.enabled);
        assert!(
            arena
                .original_model_controller(model)
                .unwrap()
                .unwrap()
                .state()
                .dirty
        );
        arena.close(model).unwrap();
    }

    #[test]
    fn disabled_unmatched_and_zero_weight_channels_are_not_prescanned() {
        let mut arena = ModelArena::default();
        let (model, keys) = load(&mut arena, parsed(&[b"moving"]));
        arena.graph.assign_scale(keys[0], [7., 8., 9.]).unwrap();
        let animation = moving(&[(b"moving", 2), (b"unmatched-scale", 8)]);
        let scale = moving(&[(b"moving", 8)]);
        let mut factory = Factory::default();
        arena
            .set_original_model_animation(model, Some(&animation), 0, 1., 0, &mut factory)
            .unwrap();
        arena
            .set_original_model_animation(model, Some(&scale), 1, 1., 0, &mut factory)
            .unwrap();
        arena.stop_original_model_animation(model, 1).unwrap();
        arena.tick_original_model_animation(model, 40).unwrap();
        assert_eq!(arena.state(keys[0]).unwrap().local.elements[12], 1.);
        assert_eq!(arena.state(keys[0]).unwrap().scale, [7., 8., 9.]);
        arena.start_original_model_animation(model, 1).unwrap();
        arena
            .set_original_model_animation_blend(model, 1, 0.)
            .unwrap();
        arena.tick_original_model_animation(model, 40).unwrap();
        assert_eq!(arena.state(keys[0]).unwrap().local.elements[12], 2.);
        assert_eq!(arena.state(keys[0]).unwrap().scale, [7., 8., 9.]);
        assert_eq!(arena.original_model_animation_time(model, 1).unwrap(), 40);
        arena.close(model).unwrap();
    }

    #[test]
    fn multiple_slots_still_stop_before_current_evaluator_destination_writes() {
        let mut arena = ModelArena::default();
        let (model, keys) = load(&mut arena, parsed(&[b"moving"]));
        arena.graph.assign_position(keys[0], [17., 0., 0.]).unwrap();
        arena.update_frame(model.root()).unwrap();
        let mut factory = Factory::default();
        let animation = moving(&[(b"moving", 2)]);
        let second = moving(&[(b"moving", 4)]);
        arena
            .set_original_model_animation(model, Some(&animation), 0, 1., 0, &mut factory)
            .unwrap();
        arena
            .set_original_model_animation(model, Some(&second), 1, 1., 0, &mut factory)
            .unwrap();
        assert!(matches!(
            arena.tick_original_model_animation(model, 40),
            Err(ModelAnimationTickError::Unsupported {
                feature: "multiple contributing slots",
                ..
            })
        ));
        assert_eq!(arena.state(keys[0]).unwrap().local.elements[12], 17.);
        let slot = arena
            .original_model_controller(model)
            .unwrap()
            .unwrap()
            .state()
            .slots[0];
        assert_eq!(
            (slot.current, slot.previous, slot.last_delta),
            (40, -40, 40)
        );
        assert!(matches!(
            arena.tick_original_model_animation(model, 40),
            Err(ModelAnimationTickError::Interrupted)
        ));
        assert_eq!(arena.original_model_animation_time(model, 0).unwrap(), 40);
        arena.close(model).unwrap();
    }

    #[test]
    fn position_rotation_scale_use_one_live_binding_and_original_destination_order() {
        for flags in [8, 10, 14] {
            let mut arena = ModelArena::default();
            let (model, keys) = load(&mut arena, parsed(&[b"moving"]));
            let animation = moving(&[(b"moving", flags)]);
            arena
                .bind_loaded_model_animation(model, Some(&animation))
                .unwrap();
            arena.tick_original_model_animation(model, 200).unwrap();
            let state = arena.state(keys[0]).unwrap();
            assert_eq!(state.scale.map(f32::to_bits), [1.5f32.to_bits(); 3]);
            assert_eq!(
                state.local.elements[12],
                if flags & 2 != 0 { 5. } else { 0. }
            );
            assert_eq!(state.flags & 8, 8);
            assert_eq!(arena.original_model_animation_time(model, 0).unwrap(), 200);
            arena.close(model).unwrap();
            arena.release(model.root()).unwrap();
            assert_eq!(arena.live_frame_count(), 0);
        }
    }

    #[test]
    fn boundary_callback_guard_runs_after_evaluation_and_previous_time_write() {
        let mut arena = ModelArena::default();
        let (model, keys) = load(&mut arena, parsed(&[b"moving"]));
        let animation = moving(&[(b"moving", 2)]);
        arena
            .set_original_model_animation(
                model,
                Some(&animation),
                0,
                1.,
                0,
                &mut Factory::default(),
            )
            .unwrap();
        arena.graph.change_flags(keys[0], 0, 0x800).unwrap();
        // Flag0x800 does not require notification during an in-range tick.
        arena.tick_original_model_animation(model, 40).unwrap();
        arena
            .set_original_model_animation_time(model, 0, 360)
            .unwrap();
        arena
            .graph
            .assign_position(model.root(), [3., 0., 0.])
            .unwrap();
        let root_before = *arena.state(model.root()).unwrap();
        assert!(matches!(
            arena.tick_original_model_animation(model, 40),
            Err(ModelAnimationTickError::Unsupported {
                feature: "animation boundary callback owner",
                ..
            })
        ));
        let slot = arena
            .original_model_controller(model)
            .unwrap()
            .unwrap()
            .state()
            .slots[0];
        assert_eq!(
            (slot.current, slot.previous, slot.last_delta),
            (400, 400, 40)
        );
        assert!(slot.enabled);
        assert_eq!(arena.state(keys[0]).unwrap().local.elements[12], 10.);
        assert_eq!(*arena.state(model.root()).unwrap(), root_before);
        arena.close(model).unwrap();
    }

    #[test]
    fn two_owned_ticks_refresh_actual_selected_skin_without_detached_pose_or_source_changes() {
        let SkinFixture {
            directory,
            mut arena,
            model,
            keys,
            source,
        } = skin_fixture();
        let visual = keys[0];
        let animation = moving(&[(b"first", 6)]);
        arena
            .set_original_model_animation(
                model,
                Some(&animation),
                0,
                1.,
                0,
                &mut Factory::default(),
            )
            .unwrap();
        arena.tick_original_model_animation(model, 0).unwrap();
        assert!(arena.owned_singlemesh_lod0_vertices(visual, 0).is_err());
        arena
            .prepare_owned_selected_singlemesh_lod(visual, 0)
            .unwrap();
        let first = arena.owned_singlemesh_lod0_vertices(visual, 0).unwrap()[0].position;
        arena.tick_original_model_animation(model, 80).unwrap();
        assert!(arena.owned_singlemesh_lod0_vertices(visual, 0).is_err());
        arena
            .prepare_owned_selected_singlemesh_lod(visual, 0)
            .unwrap();
        let second = arena.owned_singlemesh_lod0_vertices(visual, 0).unwrap()[0].position;
        assert_ne!(first, second);
        assert_eq!(arena.state(keys[1]).unwrap().local.elements[12], 2.);
        assert_eq!(source.frames[1].position, [4., 0., 0.]);
        assert_eq!(source.frames[0].lods[0].vertices[0].position, [1., 2., 3.]);
        assert_eq!(arena.original_model_animation_time(model, 0).unwrap(), 80);
        arena.publish_runtime_buffers().unwrap();
        arena.close(model).unwrap();
        std::fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn failed_later_evaluator_keeps_clock_and_pose_prefix_but_cannot_present_old_skin_or_replay() {
        let SkinFixture {
            directory,
            mut arena,
            model,
            keys,
            ..
        } = skin_fixture();
        let visual = keys[0];
        assert!(arena.owned_singlemesh_lod0_vertices(visual, 0).is_ok());
        let animation = moving(&[(b"first", 2)]);
        arena
            .set_original_model_animation(
                model,
                Some(&animation),
                0,
                1.,
                0,
                &mut Factory::default(),
            )
            .unwrap();
        let second = moving(&[(b"second", 8)]);
        arena
            .set_original_model_animation(model, Some(&second), 1, 0.5, 0, &mut Factory::default())
            .unwrap();
        let root = *arena.state(model.root()).unwrap();
        assert!(matches!(
            arena.tick_original_model_animation(model, 40),
            Err(ModelAnimationTickError::Unsupported {
                feature: "non-unit slot weight",
                ..
            })
        ));
        assert_eq!(
            arena.admit_cache_animation_source(model),
            Err(ModelError::UnsupportedActiveModelController(model))
        );
        assert_eq!(arena.state(keys[1]).unwrap().local.elements[12], 1.);
        assert_eq!(arena.state(keys[2]).unwrap().local.elements[12], 0.);
        assert_eq!(*arena.state(model.root()).unwrap(), root);
        let slot = arena
            .original_model_controller(model)
            .unwrap()
            .unwrap()
            .state()
            .slots[0];
        assert_eq!(
            (slot.current, slot.previous, slot.last_delta),
            (40, -40, 40)
        );
        let expected = ModelError::SkinPose(crate::singlemesh_pose::SkinPoseError::Source(
            "model animation pose update interrupted",
        ));
        assert_eq!(
            arena.owned_singlemesh_lod0_vertices(visual, 0),
            Err(expected.clone())
        );
        assert_eq!(
            arena.prepare_owned_selected_singlemesh_lod(visual, 0),
            Err(expected)
        );
        assert!(matches!(
            arena.tick_original_model_animation(model, 40),
            Err(ModelAnimationTickError::Interrupted)
        ));
        let after = arena
            .original_model_controller(model)
            .unwrap()
            .unwrap()
            .state()
            .slots[0];
        assert_eq!(
            (after.current, after.previous, after.last_delta),
            (slot.current, slot.previous, slot.last_delta)
        );
        arena.publish_runtime_buffers().unwrap();
        arena.close(model).unwrap();
        std::fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn note_dispatch_guard_is_reached_after_current_evaluator_destination_writes() {
        let SkinFixture {
            directory,
            mut arena,
            model,
            keys,
            ..
        } = skin_fixture();
        let mut source = moving_source(&[(b"first", 2)]);
        // File intake deliberately rejects unavailable note payloads. This
        // synthetic resource reaches the required callback-owner guard itself.
        Arc::make_mut(&mut source).tracks[0].flags |= 0x10;
        let animation = LiveAnimationResource::new(source, 2).unwrap();
        arena
            .set_original_model_animation(
                model,
                Some(&animation),
                0,
                1.,
                0,
                &mut Factory::default(),
            )
            .unwrap();
        arena.graph.change_flags(keys[1], 0, 0x200).unwrap();
        assert!(matches!(
            arena.tick_original_model_animation(model, 40),
            Err(ModelAnimationTickError::Unsupported {
                feature: "note callback/resource owner",
                ..
            })
        ));
        assert_eq!(arena.state(keys[1]).unwrap().local.elements[12], 1.);
        assert!(matches!(
            arena.owned_singlemesh_lod0_vertices(keys[0], 0),
            Err(ModelError::SkinPose(_))
        ));
        let slot = arena
            .original_model_controller(model)
            .unwrap()
            .unwrap()
            .state()
            .slots[0];
        assert_eq!((slot.current, slot.previous), (40, -40));
        arena.publish_runtime_buffers().unwrap();
        arena.close(model).unwrap();
        std::fs::remove_dir_all(directory).unwrap();
    }
    #[test]
    fn anim_is_on_slot_bounds_and_null_and_stop_start() {
        // RVA 0x33a90: index>=8 false; null controller false; live on-byte.
        let mut arena = ModelArena::default();
        let model = arena.create_model().unwrap();
        assert!(!arena.original_model_animation_is_on(model, 0).unwrap());
        assert!(!arena.original_model_animation_is_on(model, 8).unwrap());
        assert!(!arena
            .original_model_animation_is_on(model, u32::MAX)
            .unwrap());
        let mut factory = Factory::default();
        let anim = resource(&[b"m"], 2);
        arena
            .set_original_model_animation(model, Some(&anim), 0, 1., 0, &mut factory)
            .unwrap();
        // SetAnimation enables slot 0.
        assert!(arena.original_model_animation_is_on(model, 0).unwrap());
        arena.stop_original_model_animation(model, 0).unwrap();
        assert!(!arena.original_model_animation_is_on(model, 0).unwrap());
        arena.start_original_model_animation(model, 0).unwrap();
        assert!(arena.original_model_animation_is_on(model, 0).unwrap());
        // Out-of-range stop/start are no-ops; is_on still false there.
        arena.stop_original_model_animation(model, 8).unwrap();
        assert!(!arena.original_model_animation_is_on(model, 8).unwrap());
        arena.close(model).unwrap();
        arena.release(model.root()).unwrap();
        assert_eq!(arena.live_frame_count(), 0);
    }
    #[test]
    fn pose_lazy_owner_failure_words_and_no_alloc_on_blend_read() {
        // RVAs 0x340d0/0x34170/0x34210/0x342b0/0x342e0/0x34310 + 0x34090.
        use crate::animation_controller::{PoseId, PoseSetEntry};
        let mut arena = ModelArena::default();
        let (model, _) = load(&mut arena, parsed(&[b"A"]));
        let mut factory = Factory::default();
        // Absent owner: counts 0, blend writes refused without allocation,
        // read-back is +0.0.
        assert_eq!(arena.original_model_num_interpolators(model).unwrap(), 0);
        assert_eq!(
            arena
                .set_original_model_pose_blend(model, 0x3f80_0000, &mut factory)
                .unwrap(),
            0x8000_0006
        );
        assert_eq!(arena.original_model_pose_blend(model).unwrap(), 0x0000_0000);
        // Lazy allocation publishes before the delegate; a declining factory
        // reports OOM (0x80000002) with the owner still absent.
        factory.null = true;
        assert_eq!(
            arena
                .set_original_model_pose(
                    model,
                    &[PoseSetEntry {
                        frame_name: b"A".to_vec(),
                        pose: PoseId(1),
                    }],
                    &mut factory
                )
                .unwrap(),
            ANIMATION_OUT_OF_MEMORY
        );
        assert!(arena.original_model_controller(model).unwrap().is_none());
        factory.null = false;
        // First success publishes the owner; miss words keep the prefix.
        assert_eq!(
            arena
                .set_original_model_pose(
                    model,
                    &[PoseSetEntry {
                        frame_name: b"missing".to_vec(),
                        pose: PoseId(1),
                    }],
                    &mut factory
                )
                .unwrap(),
            0x8000_0006
        );
        assert!(arena.original_model_controller(model).unwrap().is_some());
        assert_eq!(arena.original_model_num_interpolators(model).unwrap(), 0);
        // Bit-exact blend through the published owner (no clamp). With no
        // eligible interpolators the read-back is +0.0 by the empty-set
        // rule (bit-exactness itself is proven by the controller-level
        // vectors, not by this write).
        assert_eq!(
            arena
                .set_original_model_pose_blend(model, 0xc000_0000, &mut factory)
                .unwrap(),
            0
        );
        assert_eq!(arena.original_model_pose_blend(model).unwrap(), 0x0000_0000);
        // Dirty-first blend-set keeps dirty on miss.
        assert_eq!(
            arena
                .set_original_model_pose_blend_set(
                    model,
                    0x3f80_0000,
                    &[PoseSetEntry {
                        frame_name: b"missing".to_vec(),
                        pose: PoseId(9),
                    }],
                    &mut factory
                )
                .unwrap(),
            0x8000_0006
        );
        assert!(
            arena
                .original_model_controller(model)
                .unwrap()
                .unwrap()
                .state()
                .dirty
        );
        // Absent controller + declining factory: OBJECTNOTFOUND with no
        // allocation and no OOM report (native never allocates here).
        let (fresh, _) = load(&mut arena, parsed(&[b"B"]));
        let mut declining = Factory {
            null: true,
            ..Default::default()
        };
        let calls_before = declining.calls;
        let failures_before = declining.failures.len();
        assert_eq!(
            arena
                .set_original_model_pose_blend_set(
                    fresh,
                    0x3f80_0000,
                    &[PoseSetEntry {
                        frame_name: b"B".to_vec(),
                        pose: PoseId(1),
                    }],
                    &mut declining
                )
                .unwrap(),
            0x8000_0006
        );
        assert!(arena.original_model_controller(fresh).unwrap().is_none());
        assert_eq!(declining.calls, calls_before);
        assert_eq!(declining.failures.len(), failures_before);
        arena.close(fresh).unwrap();
        arena.release(fresh.root()).unwrap();
        // Frame-identity targeting on a member frame: 0x1e230 retains.
        let members = arena.model(model).unwrap().frames.clone();
        let framed = arena.poses.create_pose().unwrap();
        assert_eq!(
            arena
                .set_original_model_pose_frame(model, members[0], framed, &mut factory)
                .unwrap(),
            0
        );
        assert_eq!(arena.original_model_num_interpolators(model).unwrap(), 1);
        assert_eq!(arena.poses.pose(framed).unwrap().refcount(), 2);
        // Name targeting hits and misses with a driver-created pose: the hit
        // releases the word it replaces and retains the new one (0x1e230),
        // the miss moves nothing.
        let neck = arena.poses.create_pose().unwrap();
        assert_eq!(
            arena
                .set_original_model_pose_named(model, b"A", neck, &mut factory)
                .unwrap(),
            0
        );
        assert_eq!(arena.poses.pose(neck).unwrap().refcount(), 2);
        assert_eq!(arena.poses.pose(framed).unwrap().refcount(), 1);
        assert_eq!(arena.poses.faults(), &[] as &[PoseId]);
        // Same word again: no retain, no release.
        assert_eq!(
            arena
                .set_original_model_pose_named(model, b"A", neck, &mut factory)
                .unwrap(),
            0
        );
        assert_eq!(arena.poses.pose(neck).unwrap().refcount(), 2);
        assert_eq!(
            arena
                .set_original_model_pose_named(model, b"missing", neck, &mut factory)
                .unwrap(),
            0x8000_0006
        );
        assert_eq!(arena.poses.pose(neck).unwrap().refcount(), 2);
        // ResetAllPoses goes through SetPose(NULL): the word is released.
        assert!(arena.reset_all_model_poses(model).unwrap());
        assert_eq!(arena.poses.pose(neck).unwrap().refcount(), 1);
        assert_eq!(
            arena
                .set_original_model_pose_named(model, b"A", neck, &mut factory)
                .unwrap(),
            0
        );
        assert_eq!(arena.poses.pose(neck).unwrap().refcount(), 2);
        // Clear frees the active interpolators, each releasing its word.
        arena.clear_original_model_animation(model).unwrap();
        assert_eq!(arena.poses.pose(neck).unwrap().refcount(), 1);
        assert_eq!(
            arena
                .set_original_model_pose_named(model, b"A", neck, &mut factory)
                .unwrap(),
            0
        );
        assert_eq!(arena.poses.pose(neck).unwrap().refcount(), 2);
        // Closing the controller runs the interpolator destructor release.
        arena.close(model).unwrap();
        assert_eq!(arena.poses.pose(neck).unwrap().refcount(), 1);
        assert_eq!(arena.poses.release(neck).unwrap(), 0);
        assert_eq!(arena.poses.release(framed).unwrap(), 0);
        assert_eq!(arena.poses.live_count(), 0);
        assert!(arena.poses.faults().is_empty());
        arena.release(model.root()).unwrap();
        assert_eq!(arena.live_frame_count(), 0);
    }
    #[test]
    fn times_tick_applies_per_slot_clocks_without_count_skip_and_updates_root() {
        // RVA 0x34040: null-only guard (no +0xf0 count read), per-slot tick,
        // then the live update. Returns admission, like the broadcast tick.
        let mut arena = ModelArena::default();
        let (model, _) = load(&mut arena, parsed(&[b"A"]));
        let updates = arena.state(model.root()).unwrap().update_count;
        // Null controller: no admission, no update, no effect.
        assert!(!arena
            .tick_original_model_animation_with_times(model, [5; 8])
            .unwrap());
        assert_eq!(arena.state(model.root()).unwrap().update_count, updates);
        let mut factory = Factory::default();
        // Unmatched track name: controller binds with zero evaluators, so
        // the per-slot tick runs without hitting pose-channel support.
        let anim = resource(&[b"zzz"], 2);
        arena
            .set_original_model_animation(model, Some(&anim), 0, 1., 0, &mut factory)
            .unwrap();
        // Bound controller with zero evaluators still admits (the evidenced
        // difference from the broadcast tick's count guard). The live
        // update runs (model_tick proves the call order); with nothing
        // dirty the frame counter is untouched.
        assert!(arena
            .tick_original_model_animation_with_times(model, [7, -2, 0, 0, 0, 0, 0, 0])
            .unwrap());
        assert_eq!(arena.state(model.root()).unwrap().update_count, updates);
        arena.close(model).unwrap();
        arena.release(model.root()).unwrap();
        assert_eq!(arena.live_frame_count(), 0);
    }
    #[test]
    fn reset_all_poses_null_is_noop_and_bound_clears_poses_keeping_rest() {
        // RVA 0x1e9a0: null-only guard; bound path clears pose words and sets
        // dirty, leaving blends/slots untouched.
        let mut arena = ModelArena::default();
        let (model, _) = load(&mut arena, parsed(&[b"A"]));
        assert!(!arena.reset_all_model_poses(model).unwrap());
        let mut factory = Factory::default();
        let anim = resource(&[b"zzz"], 2);
        arena
            .set_original_model_animation(model, Some(&anim), 0, 1., 0, &mut factory)
            .unwrap();
        // Dirty the controller through the pose path, then reset.
        arena
            .set_original_model_pose_blend(model, 0x4000_0000, &mut factory)
            .unwrap();
        assert!(arena.reset_all_model_poses(model).unwrap());
        let controller = arena.original_model_controller(model).unwrap().unwrap();
        // Slot clocks/flags/dirty untouched by the reset (dirty still set
        // by the preceding blend, as native leaves non-pose words alone).
        assert!(controller.state().dirty);
        assert_eq!(controller.state().slots[0].current, 0);
        arena.close(model).unwrap();
        arena.release(model.root()).unwrap();
        assert_eq!(arena.live_frame_count(), 0);
    }

    #[test]
    fn driver_animation_set_binds_retains_ticks_samples_and_releases_on_close() {
        use crate::animation_set_keys::{
            AnimationSetData, FrameAnim, ANIMF_POS, ANIMF_ROT, ANIMF_SCALE,
        };
        let mut arena = ModelArena::default();
        let (model, frames) = load(&mut arena, parsed(&[b"boneA"]));
        let bone = frames[0];

        // Build a native word image with ROT (1 key), POS (2 keys), SCALE (1 key).
        let push_f32 = |words: &mut Vec<u16>, v: f32| {
            let bits = v.to_bits();
            words.push((bits & 0xffff) as u16);
            words.push((bits >> 16) as u16);
        };
        let mut keys_words = vec![(ANIMF_ROT | ANIMF_POS | ANIMF_SCALE) as u16, 0];
        // ROT: n=1 (odd -> no pad), time=0, quat WXYZ = [1, 0, 0, 0]
        keys_words.push(1);
        keys_words.push(0);
        for v in [1.0f32, 0.0, 0.0, 0.0] {
            push_f32(&mut keys_words, v);
        }
        // POS: n=2 (even -> 1 pad word), times=[0, 10], values=[[1,2,3], [5,6,7]]
        keys_words.push(2);
        keys_words.push(0);
        keys_words.push(10);
        keys_words.push(0);
        for v in [1.0f32, 2.0, 3.0, 5.0, 6.0, 7.0] {
            push_f32(&mut keys_words, v);
        }
        // SCALE: n=1 (odd -> no pad), time=0, value=[2, 2, 2]
        keys_words.push(1);
        keys_words.push(0);
        for v in [2.0f32, 2.0, 2.0] {
            push_f32(&mut keys_words, v);
        }

        let set_key = arena.animation_sets_mut().create();
        {
            let owner = arena.animation_sets_mut().get_mut(set_key).unwrap();
            owner.set_options(2);
            owner.data = Some(AnimationSetData {
                num_anims: 1,
                end_time: 10,
                anims: vec![FrameAnim {
                    frame_name: b"boneA".to_vec(),
                    keys_words,
                    guard_lo: 0,
                    guard_hi: 0,
                }],
            });
        }
        assert_eq!(arena.animation_sets().ref_count(set_key), Ok(1));

        // Bind to slot 0: refcount increments to 2 and mode reads owner.options (2).
        let mut factory = Factory::default();
        assert_eq!(
            arena
                .set_original_model_animation_set(model, Some(set_key), 0, 1.0, 0, &mut factory)
                .unwrap(),
            0
        );
        assert_eq!(arena.animation_sets().ref_count(set_key), Ok(2));
        assert_eq!(
            arena.original_model_driver_animation_set(model, 0).unwrap(),
            Some(set_key)
        );
        assert_eq!(arena.original_model_animation_options(model, 0).unwrap(), 2);

        // Tick(0) samples t=0 -> pos=[1,2,3], scale=[2,2,2].
        assert!(arena.tick_original_model_animation(model, 0).unwrap());
        assert_eq!(arena.frame_local_position(bone).unwrap(), [1.0, 2.0, 3.0]);
        assert_eq!(arena.state(bone).unwrap().scale, [2.0, 2.0, 2.0]);

        // Tick(200 ms = frame 5) -> halfway between [1,2,3] and [5,6,7] = [3,4,5].
        assert!(arena.tick_original_model_animation(model, 200).unwrap());
        assert_eq!(arena.frame_local_position(bone).unwrap(), [3.0, 4.0, 5.0]);
        // frame_local_matrix refreshes row-major local matrix with translation in row 3.
        let mat = arena.frame_local_matrix(bone).unwrap();
        assert_eq!(mat[3], [3.0, 4.0, 5.0, 1.0]);
        assert_eq!((mat[0][0], mat[1][1], mat[2][2]), (2.0, 2.0, 2.0));

        // Same-set re-bind on slot 0: refcount unchanged (2), reads updated owner.options (1).
        arena
            .animation_sets_mut()
            .get_mut(set_key)
            .unwrap()
            .set_options(1);
        assert_eq!(
            arena
                .set_original_model_animation_set(model, Some(set_key), 0, 1.0, 0, &mut factory)
                .unwrap(),
            0
        );
        assert_eq!(arena.animation_sets().ref_count(set_key), Ok(2));
        assert_eq!(arena.original_model_animation_options(model, 0).unwrap(), 1);

        // Replace slot 0 with a second driver set B: releases set A (2 -> 1), retains B (1 -> 2).
        let set_b = arena.animation_sets_mut().create();
        assert_eq!(
            arena
                .set_original_model_animation_set(model, Some(set_b), 0, 1.0, 0, &mut factory)
                .unwrap(),
            0
        );
        assert_eq!(arena.animation_sets().ref_count(set_key), Ok(1));
        assert_eq!(arena.animation_sets().ref_count(set_b), Ok(2));
        assert_eq!(
            arena.original_model_driver_animation_set(model, 0).unwrap(),
            Some(set_b)
        );

        // duplicate_cache_animation clones slot 0 driver set B onto a second model (refcount 2 -> 3).
        let (dup_model, _) = load(&mut arena, parsed(&[b"boneA"]));
        arena.duplicate_cache_animation(dup_model, model).unwrap();
        assert_eq!(arena.animation_sets().ref_count(set_b), Ok(3));
        assert_eq!(
            arena
                .original_model_driver_animation_set(dup_model, 0)
                .unwrap(),
            Some(set_b)
        );
        // clear_original_model_animation releases dup_model's reference (3 -> 2).
        arena.clear_original_model_animation(dup_model).unwrap();
        assert_eq!(arena.animation_sets().ref_count(set_b), Ok(2));
        assert_eq!(
            arena
                .original_model_driver_animation_set(dup_model, 0)
                .unwrap(),
            None
        );
        arena.close(dup_model).unwrap();
        arena.release(dup_model.root()).unwrap();

        // Clearing slot 0 with None releases set B (2 -> 1).
        assert_eq!(
            arena
                .set_original_model_animation_set(model, None, 0, 1.0, 0, &mut factory)
                .unwrap(),
            0
        );
        assert_eq!(arena.animation_sets().ref_count(set_b), Ok(1));
        assert_eq!(arena.animation_sets_mut().release(set_b), Ok(0));

        // Re-bind set_key, release caller ref so model's IPolSet is sole owner, then close model.
        assert_eq!(
            arena
                .set_original_model_animation_set(model, Some(set_key), 0, 1.0, 0, &mut factory)
                .unwrap(),
            0
        );
        assert_eq!(arena.animation_sets_mut().release(set_key), Ok(1));
        assert_eq!(arena.animation_sets().live_count(), 1);

        // Close model: releases IPolSet's reference -> set drops to 0 and is freed!
        arena.close(model).unwrap();
        arena.release(model.root()).unwrap();
        assert_eq!(arena.animation_sets().live_count(), 0);
        assert_eq!(arena.live_frame_count(), 0);

        // Stale key is refused before creating a controller on a fresh model.
        let (model2, _) = load(&mut arena, parsed(&[b"boneA"]));
        assert!(arena
            .set_original_model_animation_set(model2, Some(set_key), 0, 1.0, 0, &mut factory)
            .is_err());
        assert!(arena.original_model_controller(model2).unwrap().is_none());
        arena.close(model2).unwrap();
        arena.release(model2.root()).unwrap();
        assert_eq!(arena.live_frame_count(), 0);
    }

    fn custom_prs_live_resource(
        name: &[u8],
        pos: [f32; 3],
        rot_wxyz: [f32; 4],
        scale: [f32; 3],
    ) -> LiveAnimationResource {
        let flags: u16 = 2 | 4 | 8;
        let mut payload = vec![0; 4 + 8];
        payload[..2].copy_from_slice(&1u16.to_le_bytes());
        payload[2..4].copy_from_slice(&10u16.to_le_bytes());
        let name_offset = payload.len() as u32;
        payload[4..8].copy_from_slice(&name_offset.to_le_bytes());
        payload.extend_from_slice(name);
        payload.push(0);
        let track_offset = payload.len() as u32;
        payload[8..12].copy_from_slice(&track_offset.to_le_bytes());
        payload.extend(flags.to_le_bytes());
        payload.extend(0u16.to_le_bytes());
        // Channel order in 5DS: ROT (4), POS (2), SCALE (8).
        for channel in [4u16, 2, 8] {
            payload.extend(2u16.to_le_bytes());
            payload.extend(0u16.to_le_bytes());
            payload.extend(10u16.to_le_bytes());
            payload.extend(0u16.to_le_bytes());
            match channel {
                4 => {
                    for _ in 0..2 {
                        for v in rot_wxyz {
                            payload.extend(v.to_le_bytes());
                        }
                    }
                }
                2 => {
                    for _ in 0..2 {
                        for v in pos {
                            payload.extend(v.to_le_bytes());
                        }
                    }
                }
                _ => {
                    for _ in 0..2 {
                        for v in scale {
                            payload.extend(v.to_le_bytes());
                        }
                    }
                }
            }
        }
        let mut bytes = b"5DS\0".to_vec();
        bytes.extend(20u16.to_le_bytes());
        bytes.extend([0; 8]);
        bytes.extend((payload.len() as u32).to_le_bytes());
        bytes.extend(payload);
        let parsed_set = Arc::new(lhr_assets::animation::parse_5ds(&bytes).unwrap());
        LiveAnimationResource::new(parsed_set, 2).unwrap()
    }

    #[test]
    fn blended_tick_cross_fades_position_rotation_and_scale_with_shortest_arc_quaternions() {
        let mut arena = ModelArena::default();
        let (model, frames) = load(&mut arena, parsed(&[b"bone"]));
        let bone = frames[0];

        let half_90 = std::f32::consts::FRAC_PI_4;
        let q0 = [1.0f32, 0.0, 0.0, 0.0];
        // Same 90-degree Y rotation encoded in the opposite quaternion hemisphere (dot < 0).
        let q1_opposite = [-half_90.cos(), 0.0, -half_90.sin(), 0.0];

        let anim0 = custom_prs_live_resource(b"bone", [0.0, 4.0, 8.0], q0, [1.0, 2.0, 3.0]);
        let anim1 =
            custom_prs_live_resource(b"bone", [4.0, 8.0, 0.0], q1_opposite, [5.0, 6.0, 7.0]);

        let mut factory = Factory::default();
        arena
            .set_original_model_animation(model, Some(&anim0), 0, 0.75, 0, &mut factory)
            .unwrap();
        arena
            .set_original_model_animation(model, Some(&anim1), 1, 0.25, 0, &mut factory)
            .unwrap();

        // 0.75 / 0.25 blend succeeds without Unsupported("multiple contributing slots").
        assert!(arena.tick_blended_model_animation(model, 0).unwrap());
        let pos_75_25 = arena.frame_local_position(bone).unwrap();
        let scale_75_25 = arena.state(bone).unwrap().scale;
        let rot_75_25 = arena.state(bone).unwrap().rotation.wxyz;
        for (actual, expected) in pos_75_25.iter().zip([1.0f32, 5.0, 6.0]) {
            assert!((actual - expected).abs() < 1e-5, "{actual} vs {expected}");
        }
        for (actual, expected) in scale_75_25.iter().zip([2.0f32, 3.0, 4.0]) {
            assert!((actual - expected).abs() < 1e-5, "{actual} vs {expected}");
        }
        let raw_w = 0.75 + 0.25 * half_90.cos();
        let raw_y = 0.25 * half_90.sin();
        let norm = (raw_w * raw_w + raw_y * raw_y).sqrt();
        let expected_rot_75_25 = [raw_w / norm, 0.0, raw_y / norm, 0.0];
        for (actual, expected) in rot_75_25.iter().zip(expected_rot_75_25) {
            assert!((actual - expected).abs() < 1e-5, "{actual} vs {expected}");
        }

        // 0.5 / 0.5 blend: exact midpoint along shortest arc (45 deg around Y).
        arena
            .set_original_model_animation_blend(model, 0, 0.5)
            .unwrap();
        arena
            .set_original_model_animation_blend(model, 1, 0.5)
            .unwrap();
        assert!(arena.tick_blended_model_animation(model, 40).unwrap());
        let pos_50_50 = arena.frame_local_position(bone).unwrap();
        let scale_50_50 = arena.state(bone).unwrap().scale;
        let rot_50_50 = arena.state(bone).unwrap().rotation.wxyz;
        for (actual, expected) in pos_50_50.iter().zip([2.0f32, 6.0, 4.0]) {
            assert!((actual - expected).abs() < 1e-5, "{actual} vs {expected}");
        }
        for (actual, expected) in scale_50_50.iter().zip([3.0f32, 4.0, 5.0]) {
            assert!((actual - expected).abs() < 1e-5, "{actual} vs {expected}");
        }
        let half_45 = std::f32::consts::FRAC_PI_8;
        let expected_rot_50_50 = [half_45.cos(), 0.0, half_45.sin(), 0.0];
        for (actual, expected) in rot_50_50.iter().zip(expected_rot_50_50) {
            assert!((actual - expected).abs() < 1e-5, "{actual} vs {expected}");
        }

        // Opposite-hemisphere identical rotation (q and -q) at 0.5 / 0.5 stays normalized, never cancels.
        let anim_neg_id =
            custom_prs_live_resource(b"bone", [0.0, 0.0, 0.0], [-1.0, 0.0, 0.0, 0.0], [1.0; 3]);
        arena
            .set_original_model_animation(model, Some(&anim_neg_id), 1, 0.5, 0, &mut factory)
            .unwrap();
        assert!(arena.tick_blended_model_animation(model, 40).unwrap());
        let rot_same = arena.state(bone).unwrap().rotation.wxyz;
        for (actual, expected) in rot_same.iter().zip([1.0f32, 0.0, 0.0, 0.0]) {
            assert!((actual - expected).abs() < 1e-5, "{actual} vs {expected}");
        }

        arena.close(model).unwrap();
        arena.release(model.root()).unwrap();
        assert_eq!(arena.live_frame_count(), 0);
    }

    #[test]
    fn blended_tick_supports_driver_animation_sets_and_skips_inactive_or_nonpositive_slots() {
        use crate::animation_set_keys::{
            AnimationSetData, FrameAnim, ANIMF_POS, ANIMF_ROT, ANIMF_SCALE,
        };
        let build_driver_set =
            |arena: &mut ModelArena, pos: [f32; 3], rot_wxyz: [f32; 4], scale: [f32; 3]| {
                let push_f32 = |words: &mut Vec<u16>, v: f32| {
                    let bits = v.to_bits();
                    words.push((bits & 0xffff) as u16);
                    words.push((bits >> 16) as u16);
                };
                let mut keys_words = vec![(ANIMF_ROT | ANIMF_POS | ANIMF_SCALE) as u16, 0];
                keys_words.push(1);
                keys_words.push(0);
                for v in rot_wxyz {
                    push_f32(&mut keys_words, v);
                }
                keys_words.push(1);
                keys_words.push(0);
                for v in pos {
                    push_f32(&mut keys_words, v);
                }
                keys_words.push(1);
                keys_words.push(0);
                for v in scale {
                    push_f32(&mut keys_words, v);
                }
                let key = arena.animation_sets_mut().create();
                let owner = arena.animation_sets_mut().get_mut(key).unwrap();
                owner.set_options(2);
                owner.data = Some(AnimationSetData {
                    num_anims: 1,
                    end_time: 10,
                    anims: vec![FrameAnim {
                        frame_name: b"boneA".to_vec(),
                        keys_words,
                        guard_lo: 0,
                        guard_hi: 0,
                    }],
                });
                key
            };

        let mut arena = ModelArena::default();
        let (model, frames) = load(&mut arena, parsed(&[b"boneA"]));
        let bone = frames[0];

        let half_90 = std::f32::consts::FRAC_PI_4;
        let set0 = build_driver_set(
            &mut arena,
            [10.0, 0.0, 0.0],
            [1.0, 0.0, 0.0, 0.0],
            [1.0, 1.0, 1.0],
        );
        let set1 = build_driver_set(
            &mut arena,
            [2.0, 8.0, 4.0],
            [-half_90.cos(), 0.0, 0.0, -half_90.sin()],
            [5.0, 5.0, 5.0],
        );
        let set2 = build_driver_set(
            &mut arena,
            [999.0, 999.0, 999.0],
            [0.0, 1.0, 0.0, 0.0],
            [99.0, 99.0, 99.0],
        );

        let mut factory = Factory::default();
        // Unnormalized weights 3.0 and 1.0 normalize to 0.75 / 0.25.
        arena
            .set_original_model_animation_set(model, Some(set0), 0, 3.0, 0, &mut factory)
            .unwrap();
        arena
            .set_original_model_animation_set(model, Some(set1), 1, 1.0, 0, &mut factory)
            .unwrap();
        // Zero-weight slot 2 must not contribute.
        arena
            .set_original_model_animation_set(model, Some(set2), 2, 0.0, 0, &mut factory)
            .unwrap();

        assert!(arena.tick_blended_model_animation(model, 0).unwrap());
        let pos = arena.frame_local_position(bone).unwrap();
        let scale = arena.state(bone).unwrap().scale;
        let rot = arena.state(bone).unwrap().rotation.wxyz;
        for (actual, expected) in pos.iter().zip([8.0f32, 2.0, 1.0]) {
            assert!((actual - expected).abs() < 1e-5, "{actual} vs {expected}");
        }
        for (actual, expected) in scale.iter().zip([2.0f32, 2.0, 2.0]) {
            assert!((actual - expected).abs() < 1e-5, "{actual} vs {expected}");
        }
        let raw_w = 3.0 + 1.0 * half_90.cos();
        let raw_z = 1.0 * half_90.sin();
        let norm = (raw_w * raw_w + raw_z * raw_z).sqrt();
        for (actual, expected) in rot.iter().zip([raw_w / norm, 0.0, 0.0, raw_z / norm]) {
            assert!((actual - expected).abs() < 1e-5, "{actual} vs {expected}");
        }

        // Verify NaN weight slot is also skipped cleanly in blended mode.
        arena
            .set_original_model_animation_blend(model, 2, f32::NAN)
            .unwrap();
        assert!(arena.tick_blended_model_animation(model, 40).unwrap());
        assert_eq!(arena.frame_local_position(bone).unwrap(), pos);

        arena.close(model).unwrap();
        arena.release(model.root()).unwrap();
        assert_eq!(arena.animation_sets_mut().release(set0), Ok(0));
        assert_eq!(arena.animation_sets_mut().release(set1), Ok(0));
        assert_eq!(arena.animation_sets_mut().release(set2), Ok(0));
        assert_eq!(arena.animation_sets().live_count(), 0);
        assert_eq!(arena.live_frame_count(), 0);
    }
}
