//! Presentation resources borrowed by a recording, independent of the
//! lifetime of the opened files and of the deferred script command queue.
#![forbid(unsafe_code)]

use super::{
    ActorReferenceId, ActorWorld, AnimationSetKey, CameraKey, FrameKey, ModelArena, ModelKey,
    SQuat, SessionCutsceneHost,
};
use crate::model_loading::ModelError;

#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct RecordedVisuals {
    pub(super) error: Option<String>,
    pub(super) humans: Vec<HumanChannels>,
    pub(super) poses: Vec<(ActorReferenceId, ModelKey)>,
    pub(super) doors: Vec<(ActorReferenceId, FrameKey)>,
    cameras: Vec<RecordedCamera>,
}

/// Non-owning identities. A subsequent PERSON_PLAYANIM can bind one
/// of the two channels while the recording still owns the other one.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct HumanChannels {
    pub(super) actor: ActorReferenceId,
    pub(super) model: ModelKey,
    slots: [Option<AnimationSetKey>; 2],
    generation: [u64; 2],
    outgoing: [Option<(AnimationSetKey, f32, bool)>; 2],
    used_machine: bool,
    pub(super) last_motion: Option<i32>,
}

impl HumanChannels {
    pub(super) fn acquire(
        actor: ActorReferenceId,
        model: ModelKey,
        arena: &ModelArena,
    ) -> Result<Self, String> {
        let mut outgoing = [None; 2];
        let mut generation = [0; 2];
        if let Some(controller) = arena
            .original_model_controller(model)
            .map_err(|e| format!("recorder model controller: {e:?}"))?
        {
            for slot in 0..2 {
                generation[slot] = controller.binding_generation(slot).unwrap_or_default();
                if let Some(set) = controller.driver_animation(slot) {
                    let state = &controller.state().slots[slot];
                    outgoing[slot] = Some((set, state.weight, state.enabled));
                }
            }
        }
        Ok(Self {
            actor,
            model,
            slots: [None; 2],
            generation,
            outgoing,
            used_machine: false,
            last_motion: None,
        })
    }

    pub(super) fn remember(
        &mut self,
        arena: &ModelArena,
        acquired: [Option<AnimationSetKey>; 2],
        catalog: bool,
    ) -> Result<(), String> {
        for (slot, key) in acquired.into_iter().enumerate() {
            if let Some(set) = key {
                self.slots[slot] = Some(set);
                self.outgoing[slot] = None;
                self.used_machine |= catalog;
                self.generation[slot] = arena
                    .original_model_controller(self.model)
                    .map_err(|e| format!("recorder model controller: {e:?}"))?
                    .and_then(|controller| controller.binding_generation(slot))
                    .ok_or("missing recorder animation slot")?;
            }
        }
        Ok(())
    }

    pub(super) fn current(&self, arena: &ModelArena) -> bool {
        arena
            .original_model_controller(self.model)
            .is_ok_and(|controller| {
                (0..2).all(|slot| {
                    controller
                        .and_then(|c| c.binding_generation(slot))
                        .unwrap_or_default()
                        == self.generation[slot]
                })
            })
    }

    pub(super) fn unbind(
        &mut self,
        arena: &mut ModelArena,
        only: Option<AnimationSetKey>,
    ) -> Result<(), String> {
        if arena.model(self.model).is_err() {
            self.slots.fill(None);
            return Ok(());
        }
        for (slot, owned) in self.slots.iter_mut().enumerate() {
            let controller = arena
                .original_model_controller(self.model)
                .map_err(|e| format!("recorder model controller: {e:?}"))?;
            if controller.and_then(|c| c.binding_generation(slot)) != Some(self.generation[slot]) {
                *owned = None;
                continue;
            }
            // PlayStep also blends and stops the previous idle channel.
            // If that binding survived, return it to its original owner.
            if only.is_none() {
                if let Some((set, weight, running)) = self.outgoing[slot] {
                    if controller.and_then(|c| c.driver_animation(slot)) == Some(set) {
                        arena
                            .set_original_model_animation_blend(self.model, slot as u32, weight)
                            .map_err(|e| format!("recorder restore blend: {e:?}"))?;
                        if running {
                            arena
                                .start_original_model_animation(self.model, slot as u32)
                                .map_err(|e| format!("recorder resume animation: {e:?}"))?;
                        }
                    }
                    continue;
                }
            }
            let Some(set) = *owned else { continue };
            if only.is_some_and(|key| key != set) {
                continue;
            }
            let slot = slot as u32;
            let current = arena
                .original_model_driver_animation_set(self.model, slot)
                .map_err(|e| format!("recorder GetAnimationSet({slot}): {e:?}"))?;
            if current == Some(set) {
                arena
                    .stop_original_model_animation(self.model, slot)
                    .map_err(|e| format!("recorder StopAnimation({slot}): {e:?}"))?;
                let result = arena
                    .set_model_animation_set_host(self.model, None, slot, 0.0, 0)
                    .map_err(|e| format!("recorder unbind slot {slot}: {e:?}"))?;
                if result != 0 {
                    return Err(format!("recorder unbind slot {slot}: {result:#x}"));
                }
            }
            *owned = None;
        }
        Ok(())
    }
}

type CameraTransform = ([f32; 3], SQuat);

#[derive(Clone, Debug, PartialEq)]
struct RecordedCamera {
    key: CameraKey,
    orig_parent: Option<FrameKey>,
    original_transform: Option<CameraTransform>,
    original_range: Option<[f32; 2]>,
    original_fov: Option<f32>,
    applied_transform: Option<(u64, CameraTransform)>,
    applied_range: Option<u64>,
    applied_fov: Option<u64>,
}

fn camera_transform(arena: &ModelArena, key: CameraKey) -> Option<CameraTransform> {
    let state = arena.state(key.frame()).ok()?;
    Some((
        [
            state.local.elements[12],
            state.local.elements[13],
            state.local.elements[14],
        ],
        state.rotation,
    ))
}

impl RecordedVisuals {
    /// Camera writes can be interleaved with script locks and FOV changes.
    /// Save the latest independent values before borrowing the camera again.
    /// The graph also accepts direct frame transforms, hence the pose check.
    pub(super) fn write_camera(
        &mut self,
        arena: &mut ModelArena,
        key: CameraKey,
        apply: impl FnOnce(&mut ModelArena) -> Result<(), ModelError>,
    ) {
        let result = (|| {
            let before = arena.camera(key)?.writes;
            let index = match self.cameras.iter().position(|entry| entry.key == key) {
                Some(index) => index,
                None => {
                    self.cameras.push(RecordedCamera {
                        key,
                        orig_parent: None,
                        original_transform: None,
                        original_range: None,
                        original_fov: None,
                        applied_transform: None,
                        applied_range: None,
                        applied_fov: None,
                    });
                    self.cameras.len() - 1
                }
            };
            let camera = &mut self.cameras[index];
            let pose = camera_transform(arena, key);
            if camera.applied_transform != pose.map(|pose| (before.pose, pose)) {
                camera.original_transform = pose;
                camera.orig_parent = arena.links(key.frame()).ok().and_then(|l| l.parent);
            }
            if camera.applied_range != Some(before.range) {
                camera.original_range = arena.camera_clip_range(key)?;
            }
            if camera.applied_fov != Some(before.fov) {
                camera.original_fov = arena.camera_fov(key)?;
            }
            // A projection or Update failure can follow a successful write.
            let applied = apply(arena);
            let after = arena.camera(key)?.writes;
            if before.pose != after.pose {
                camera.applied_transform =
                    camera_transform(arena, key).map(|pose| (after.pose, pose));
            }
            if before.range != after.range {
                camera.applied_range = Some(after.range);
            }
            if before.fov != after.fov {
                camera.applied_fov = Some(after.fov);
            }
            applied
        })();
        if let Err(error) = result {
            self.error
                .get_or_insert_with(|| format!("recorder camera: {error:?}"));
        }
    }

    // Camera restoration is a live host responsibility. Each property can
    // have a newer owner even if the scene still uses the same camera.
    pub(super) fn release_cameras(&mut self, arena: &mut ModelArena) -> Result<(), String> {
        while let Some(camera) = self.cameras.last() {
            let key = camera.key;
            if let Ok(writes) = arena.camera(key).map(|frame| frame.writes) {
                let mut changed = false;
                if let Some((pos, rot)) = camera.original_transform {
                    if camera.applied_transform.is_some()
                        && camera_transform(arena, key).map(|pose| (writes.pose, pose))
                            == camera.applied_transform
                    {
                        let current_parent = arena.links(key.frame()).ok().and_then(|l| l.parent);
                        let target_parent = camera.orig_parent.filter(|&p| arena.frame(p).is_ok());
                        if current_parent != target_parent {
                            arena
                                .link_frame(key.frame(), target_parent, 0)
                                .map_err(|e| format!("recorder camera parent: {e:?}"))?;
                        }
                        arena
                            .set_frame_position(key.frame(), pos)
                            .map_err(|e| format!("recorder camera position: {e:?}"))?;
                        arena
                            .graph
                            .assign_rotation(key.frame(), rot)
                            .map_err(|e| format!("recorder camera rotation: {e:?}"))?;
                        changed = true;
                    }
                }
                if let Some([near, far]) = camera.original_range {
                    if camera.applied_range == Some(writes.range) {
                        arena
                            .camera_set_range(key, near, far)
                            .map_err(|e| format!("recorder camera range: {e:?}"))?;
                        changed = true;
                    }
                }
                if let Some(fov) = camera.original_fov {
                    if camera.applied_fov == Some(writes.fov) {
                        arena
                            .camera_set_fov(key, fov)
                            .map_err(|e| format!("recorder camera FOV: {e:?}"))?;
                        changed = true;
                    }
                }
                if changed {
                    arena
                        .camera_update(key)
                        .map_err(|e| format!("recorder camera update: {e:?}"))?;
                }
            }
            self.cameras.pop();
        }
        Ok(())
    }
}

pub(super) fn set_pose_blend(
    arena: &mut ModelArena,
    model: ModelKey,
    weight: f32,
) -> Result<bool, String> {
    arena
        .set_model_pose_blend(model, weight)
        .map(|code| code == 0)
        .map_err(|e| format!("recorder SetPoseBlend({weight}): {e:?}"))
}

impl SessionCutsceneHost {
    // PlayStep ticks the entire model, even before a delayed first key.
    // A replacement in either channel hands the clock to the new owner.
    pub(crate) fn advances_model_clock(&self, arena: &ModelArena, frame: FrameKey) -> bool {
        self.visuals
            .humans
            .iter()
            .any(|entry| entry.model.root() == frame && entry.current(arena))
    }

    /// mafia-re 2a0d9f5 game/mission/C_recorder.cpp:1948-1974. Global
    /// humans regain their pose blend and retain the recorded placement.
    /// Only doors regain an actor transform. Standalone prop frames are
    /// borrowed by this host and return to their original scene placement.
    pub(crate) fn release_visuals(
        &mut self,
        arena: &mut ModelArena,
        mut world: Option<&mut ActorWorld>,
    ) -> Result<(), String> {
        self.active_camera_pose = None;
        self.visuals.release_cameras(arena)?;
        while let Some(channels) = self.visuals.humans.last_mut() {
            let reset_machine = channels.used_machine && channels.current(arena);
            channels.unbind(arena, None)?;
            if let Some(actors) = world.as_deref_mut() {
                if actors.state(channels.actor).is_ok_and(|base| {
                    base.frame_id() == Some(arena.lookup_reference(channels.model.root()))
                }) {
                    actors
                        .human_mut(channels.actor)
                        .map_err(|e| format!("recorder human release: {e:?}"))?
                        .finish_recorded_motion(channels.last_motion, reset_machine);
                }
            }
            self.visuals.humans.pop();
        }
        for &(actor, model) in &self.visuals.poses {
            if world.as_deref().is_some_and(|actors| {
                actors.is_global_actor(Some(actor))
                    && actors.state(actor).is_ok_and(|base| {
                        base.frame_id() == Some(arena.lookup_reference(model.root()))
                    })
            }) && arena.model(model).is_ok()
            {
                set_pose_blend(arena, model, 1.0)?;
            }
        }
        self.visuals.poses.clear();
        while let Some(&(frame, position, rotation, on, orig_parent)) = self.saved_frames.last() {
            let door = self.visuals.doors.iter().find(|(_, key)| *key == frame);
            let restore = door.is_none_or(|&(actor, _)| {
                world.as_deref().is_some_and(|actors| {
                    actors.is_global_actor(Some(actor))
                        && actors.state(actor).is_ok_and(|base| {
                            base.frame_id() == Some(arena.lookup_reference(frame))
                        })
                })
            });
            if restore && arena.frame(frame).is_ok() {
                let current_parent = arena.links(frame).ok().and_then(|l| l.parent);
                let target_parent = orig_parent.filter(|&p| arena.frame(p).is_ok());
                if current_parent != target_parent {
                    arena
                        .link_frame(frame, target_parent, 0)
                        .map_err(|e| format!("recorder frame parent: {e:?}"))?;
                }
                arena
                    .set_frame_position(frame, position)
                    .map_err(|e| format!("recorder frame position: {e:?}"))?;
                arena
                    .graph
                    .assign_rotation(frame, rotation)
                    .map_err(|e| format!("recorder frame rotation: {e:?}"))?;
                if door.is_none() {
                    arena
                        .set_frame_on(frame, on)
                        .map_err(|e| format!("recorder frame visibility: {e:?}"))?;
                }
                arena
                    .update_frame(frame)
                    .map_err(|e| format!("recorder frame update: {e:?}"))?;
            }
            self.saved_frames.pop();
        }
        self.visuals.doors.clear();
        Ok(())
    }
}
