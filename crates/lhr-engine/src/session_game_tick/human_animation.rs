//! Resolve a motion selected by the gameplay or city host against the live
//! human. Explicit script playback continues to own its own model slots.
#![forbid(unsafe_code)]

use super::{
    catalog_codes_for, ActorReferenceId, AnimationSetKey, FrameKey, HumanAnimBlender, HumanAnimKey,
    HumanAnimSetCache, MissionLoadSession, ModelKey,
};
use crate::animation_blending::SetAnimBackend;
use crate::mission_load_session::actors_game_init::SessionSetAnimBackend;

/// A named clip that failed to open must not select the original clip.
/// mafia-re 2a0d9f5 game/actors/C_animations.cpp:329-333.
pub(in crate::mission_load_session) enum MotionClip {
    Catalog,
    Replacement(Option<AnimationSetKey>),
}

impl MotionClip {
    pub(in crate::mission_load_session) fn or_catalog(
        self,
        load: impl FnOnce() -> Option<AnimationSetKey>,
    ) -> Option<AnimationSetKey> {
        match self {
            Self::Catalog => load(),
            Self::Replacement(set) => set,
        }
    }
}

impl MissionLoadSession {
    /// mafia-re 2a0d9f5 game/actors/C_human.cpp:2965-2998. ChangeAnim
    /// changes a filename, not a playing model. Resolve the name on the
    /// next pose selection, before the host's shared catalog cache. City
    /// clips travel with the detached CityTickState during its tick.
    pub(in crate::mission_load_session) fn changed_human_clip(
        &mut self,
        actor: ActorReferenceId,
        frame: FrameKey,
        code: u32,
        city_cache: Option<&mut HumanAnimSetCache>,
    ) -> Result<MotionClip, String> {
        let world = &self
            .loader
            .as_ref()
            .ok_or("missing human animation world")?
            .content
            .actors
            .world;
        let base = world
            .state(actor)
            .map_err(|e| format!("animation actor: {e:?}"))?;
        if base.frame_id() != Some(self.arena.lookup_reference(frame)) {
            return Ok(MotionClip::Catalog);
        }
        let human = world
            .human(actor)
            .map_err(|e| format!("animation human: {e:?}"))?;
        let Some(name) = human.person_anim_name(code as i32, |_| None) else {
            return Ok(MotionClip::Catalog);
        };
        if self.host_message_pump.mode().is_none() {
            return Err(format!(
                "ChangeAnim({name}): animation message pump unavailable"
            ));
        }
        let cache = city_cache.unwrap_or(&mut self.gameplay_tick.player_anim_cache);
        let mut backend = SessionSetAnimBackend {
            model: ModelKey(frame),
            script_slots: None,
            arena: &mut self.arena,
            caches: &mut self.caches,
            cache_memory: &mut self.cache_memory,
            installation: &self.installation,
            ls3df_loading_anim: &mut self.ls3df_loading_anim,
            host_message_pump: &mut self.host_message_pump,
        };
        cache
            .resolve_replacement(&name, || backend.create_anim_set(name.as_bytes()))
            .map(MotionClip::Replacement)
    }

    pub(super) fn gameplay_human_clip(
        &mut self,
        actor: Option<ActorReferenceId>,
        frame: FrameKey,
        key: HumanAnimKey,
    ) -> Result<Option<AnimationSetKey>, String> {
        let clip = match actor {
            Some(actor) => self.changed_human_clip(actor, frame, catalog_codes_for(key).0, None)?,
            None => MotionClip::Catalog,
        };
        Ok(clip.or_catalog(|| self.resolve_player_anim_set(key)))
    }

    // mafia-re 2a0d9f5 game/actors/C_animations.cpp:329-333,491-514.
    // A failed SetAnim does not stop the old slots or their cross-fade.
    // Never adopt a controller that another owner has since rebound.
    pub(super) fn running_human_clip(
        &self,
        model: ModelKey,
        blender: &HumanAnimBlender,
    ) -> Option<(HumanAnimKey, AnimationSetKey)> {
        let key = blender.active_key?;
        let active = blender.slot_sets[blender.active_slot as usize]?;
        for (slot, &set) in blender.slot_sets.iter().enumerate() {
            if self
                .arena
                .original_model_driver_animation_set(model, slot as u32)
                .ok()?
                != set
            {
                return None;
            }
        }
        Some((key, active))
    }
}
