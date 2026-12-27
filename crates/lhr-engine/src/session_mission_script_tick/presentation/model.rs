//! Model slot zero and the mission's ordered animation list.
#![forbid(unsafe_code)]

use super::{frame_key, FrameReferenceId, MissionLoadSession, ModelArena, PresentationOwners};
use crate::animation_blending::{SetAnimBackend, I3DANIMOP_LOOP};
use crate::frame_transform::{FrameKey, FrameKind};
use crate::mission_load_session::actors_game_init::SessionSetAnimBackend;
use crate::mission_scene_loading::AnimatedSceneModel;
use crate::model_loading::ModelKey;

impl<'a> PresentationOwners<'a> {
    pub(in crate::mission_load_session) fn with_animation_models(
        mut self,
        models: &'a mut Vec<AnimatedSceneModel>,
    ) -> Self {
        self.animation_models = Some(models);
        self
    }

    // mafia-re 2a0d9f5 game/mission/C_program.cpp:5134-5152,
    // game/mission/Mission.cpp:169-182. The caller releases its set even
    // when the model was already in the list or rejected the new binding.
    pub(super) fn play_model(
        &mut self,
        arena: &mut ModelArena,
        frame: FrameReferenceId,
        name: &[u8],
    ) -> Result<(), String> {
        let key = frame_key(arena, frame)?;
        if arena
            .state(key)
            .map_err(|e| format!("MODEL_PLAYANIM: {e:?}"))?
            .kind
            != FrameKind::Model
        {
            return Ok(());
        }
        let models = self
            .animation_models
            .as_deref_mut()
            .ok_or("MODEL_PLAYANIM: mission model list unavailable")?;
        let model = ModelKey(key);
        let mut backend = SessionSetAnimBackend {
            model,
            script_slots: None,
            arena,
            caches: self.caches,
            cache_memory: self.cache_memory,
            installation: self.installation,
            ls3df_loading_anim: self.loading_anim,
            host_message_pump: self.pump,
        };
        let Some(set) = backend.create_anim_set(name)? else {
            return Ok(());
        };
        let result = (|| {
            backend.set_anim_options(set, I3DANIMOP_LOOP)?;
            backend.model_set_animation(set, 0, 1.0, 0)?;
            let bound = backend
                .arena
                .original_model_driver_animation_set(model, 0)
                .map_err(|e| format!("MODEL_PLAYANIM GetAnimationSet: {e:?}"))?;
            if bound != Some(set) {
                return Err("MODEL_PLAYANIM: slot zero did not retain the requested set".to_owned());
            }
            if !models.iter().rev().any(|entry| entry.model == key) {
                models.push(AnimatedSceneModel {
                    model: key,
                    game_model: true,
                });
            }
            Ok(())
        })();
        let release = backend.release_anim_set(set);
        result.and(release)
    }

    // The lookup owner already stopped slot zero and validated the reference.
    // mafia-re 2a0d9f5 game/mission/Mission.cpp:186-195.
    pub(in crate::mission_load_session) fn remove_animation_model(
        &mut self,
        frame: FrameReferenceId,
    ) -> Result<(), String> {
        let models = self
            .animation_models
            .as_deref_mut()
            .ok_or("MODEL_STOPANIM: mission model list unavailable")?;
        remove_model(models, FrameKey(frame.identity()));
        Ok(())
    }
}

pub(in crate::mission_load_session) fn remove_model(
    models: &mut Vec<AnimatedSceneModel>,
    frame: FrameKey,
) {
    if let Some(index) = models.iter().rposition(|entry| entry.model == frame) {
        models.remove(index);
    }
}

impl MissionLoadSession {
    // mafia-re 2a0d9f5 game/mission/Mission.cpp:559-575. A program that
    // starts an animation during Game::Tick sees its first step next tick.
    pub(in crate::mission_load_session) fn tick_script_models(
        &mut self,
        dt_ms: u32,
    ) -> Result<(), String> {
        let loader = self.loader.as_ref().ok_or("missing mission model list")?;
        for entry in loader.anim_models.iter().rev() {
            let model = ModelKey(entry.model);
            // Scene2's existing list entries can receive a new script set
            // without changing their original game_model flag. Limit this
            // bridge to bindings backed by the driver animation-set owner.
            if self
                .arena
                .original_model_driver_animation_set(model, 0)
                .map_err(|e| format!("mission GetAnimationSet: {e:?}"))?
                .is_some()
            {
                self.arena
                    .tick_original_model_animation(model, dt_ms as i32)
                    .map_err(|e| format!("mission animation {model:?}: {e:?}"))?;
            }
        }
        Ok(())
    }
}
