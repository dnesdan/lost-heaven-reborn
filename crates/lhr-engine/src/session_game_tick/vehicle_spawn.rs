//! Bind additional mission models using the same actor factory, vehicle
//! resources, frame ownership and terminal destruction as the scene loader.
#![forbid(unsafe_code)]

use super::*;
use crate::actor_world::set_frame_actor;
use crate::mission_content_loading::SetupActorKind;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct BoundActor {
    pub id: ActorReferenceId,
    pub frame: FrameKey,
}

impl MissionLoadSession {
    /// Caller supplies a validated model name relative to the models directory.
    /// No slot or raw frame identifier from a save is used as an actor handle.
    pub(super) fn spawn_gameplay_actor(
        &mut self,
        kind: SetupActorKind,
        model_file: &str,
        label: &str,
        pos: [f32; 3],
        dir: [f32; 3],
    ) -> Result<BoundActor, String> {
        let bound = self.attach_gameplay_actor(kind, model_file, label, pos, dir)?;
        let scene = self
            .scene()
            .map_err(|e| format!("actor scene: {e:?}"))?
            .ok_or("cannot initialize an actor without a scene")?;
        match kind {
            SetupActorKind::Car => {
                self.car_game_init_in_session(scene, bound.id)?;
            }
            SetupActorKind::Player => {
                self.player_game_init_in_session(scene, bound.id)?;
            }
        }
        Ok(bound)
    }

    /// During a scene change the normal ActorsGameInit pass still lies ahead.
    /// Attach now for script lookups and let that pass initialize the actor once.
    pub(super) fn attach_gameplay_actor(
        &mut self,
        kind: SetupActorKind,
        model_file: &str,
        label: &str,
        pos: [f32; 3],
        dir: [f32; 3],
    ) -> Result<BoundActor, String> {
        let scene = self
            .scene()
            .map_err(|e| format!("actor scene: {e:?}"))?
            .ok_or("cannot spawn an actor without a scene")?;
        let primary = self
            .arena
            .scene_primary_sector(scene)
            .map_err(|e| format!("actor sector: {e:?}"))?;
        let model = self
            .driver
            .create_model_frame(&mut self.arena, &self.resources, scene)
            .map_err(|e| format!("create {label}: {e:?}"))?;
        let frame = model.root();
        let mut attached = false;
        let result = (|| {
            let code = self
                .caches
                .open_static_model(
                    &mut self.arena,
                    &self.installation,
                    model,
                    model_file.as_bytes(),
                    &mut self.cache_memory,
                )
                .map_err(|e| format!("open {model_file}: {e:?}"))?;
            if code != 0 {
                return Err(format!("cannot load {model_file} (status {code})"));
            }
            self.arena
                .rename_original_model(model, Some(label.as_bytes()))
                .map_err(|e| format!("rename {label}: {e:?}"))?;
            self.arena
                .link_frame(frame, Some(primary.frame()), 0)
                .map_err(|e| format!("link {label}: {e:?}"))?;
            self.arena
                .set_frame_position(frame, pos)
                .map_err(|e| format!("place {label}: {e:?}"))?;
            self.arena
                .set_frame_direction(frame, dir, 0.0)
                .map_err(|e| format!("orient {label}: {e:?}"))?;
            self.arena
                .set_frame_on(frame, 1)
                .map_err(|e| format!("show {label}: {e:?}"))?;
            self.arena
                .update_frame(frame)
                .map_err(|e| format!("update {label}: {e:?}"))?;
            if matches!(kind, SetupActorKind::Car) {
                self.sanitize_missing_traffic_light_projector_properties(model)?;
            }

            let reference = self.arena.lookup_reference(frame);
            let owner = &mut self
                .loader
                .as_mut()
                .ok_or("no mission actor factory")?
                .content;
            let id = owner
                .create_setup_actor(kind)
                .map_err(|e| format!("create {label} actor: {e:?}"))?
                .ok_or_else(|| format!("no actor allocated for {label}"))?;
            let result = owner.init_setup_actor(id, reference, &mut self.arena, &self.installation);
            // Init may fail after taking the frame. Assign its creator reference
            // exactly once even in that case, before propagating the failure.
            let state = owner
                .actors
                .world
                .state_mut_inner(id)
                .map_err(|e| format!("bind {label}: {e:?}"))?;
            if state.frame == Some(reference) {
                state.set_own_frame(true);
                attached = true;
            }
            if !result.map_err(|e| format!("init {model_file}: {e:?}"))? || !attached {
                return Err(format!("{model_file} has no usable {kind:?} actor binding"));
            }
            let record = self
                .arena
                .create_actor_data_record(Some(id))
                .map_err(|e| format!("create {label} frame data: {e:?}"))?;
            if let Err(e) = set_frame_actor(&mut self.arena, frame, Some(record)) {
                let _ = self.arena.set_actor_data_record(record, None);
                return Err(e);
            }
            owner
                .add_setup_actor(id)
                .map_err(|e| format!("register {label}: {e:?}"))?;
            Ok(BoundActor { id, frame })
        })();
        if !attached {
            let _ = self.arena.link_frame(frame, None, 0);
            self.arena
                .release(frame)
                .map_err(|e| format!("release {label}: {e:?}"))?;
        }
        result
    }
}
