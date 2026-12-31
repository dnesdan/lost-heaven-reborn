//! Resolve a motion selected by the gameplay or city host against the live
//! human. Explicit script playback continues to own its own model slots.
#![forbid(unsafe_code)]

use super::{
    catalog_codes_for, ActorReferenceId, AnimationSetKey, FrameKey, HumanAnimBlender, HumanAnimKey,
    HumanAnimSetCache, HumanLocomotionKind, HumanWeaponStance, MissionLoadSession, ModelKey,
};
use crate::animation_blending::SetAnimBackend;
use crate::human_anim_blender::{reload_clip_name, weapon_stance_for_item};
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

    fn resolve_player_named_anim_clip(
        &mut self,
        frame: FrameKey,
        name: &str,
    ) -> Option<AnimationSetKey> {
        self.host_message_pump.mode()?;
        let cache = &mut self.gameplay_tick.player_anim_cache;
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
            .resolve_replacement(name, || Ok(backend.create_anim_set(name.as_bytes()).ok().flatten()))
            .ok()
            .flatten()
    }

    /// Resolve effective stance/locomotion for Tommy's on-foot combat posture:
    /// - Reloading plays the weapon's authentic reload clip while `combat.is_reloading()`.
    /// - Aiming while stationary (`current_input.aim_held`) plays the authentic
    ///   weapon-specific aiming stance (two-handed SMG/Rifle/Shotgun or Pistol).
    pub(super) fn effective_player_anim_key(&self, key: HumanAnimKey) -> HumanAnimKey {
        if matches!(
            key.loco,
            HumanLocomotionKind::CarDriver
                | HumanLocomotionKind::FormulaDriver
                | HumanLocomotionKind::CarPassenger
                | HumanLocomotionKind::Death
                | HumanLocomotionKind::HitReaction
                | HumanLocomotionKind::Jump
                | HumanLocomotionKind::Lockpick
                | HumanLocomotionKind::MeleeSwing
                | HumanLocomotionKind::MeleeBlock
        ) || self.gameplay_tick.in_car.is_some()
            || self.gameplay_tick.in_tram.is_some()
            || self.gameplay_tick.combat.game_over
            || self.player_carry_action().is_some()
        {
            return key;
        }
        let item_id = self.gameplay_tick.weapons.active_item_id();
        let stance = if self.gameplay_tick.weapons.holstered {
            key.stance
        } else {
            let from_item = weapon_stance_for_item(item_id, false);
            if from_item != HumanWeaponStance::Unarmed {
                from_item
            } else {
                key.stance
            }
        };
        if stance == HumanWeaponStance::Unarmed {
            return key;
        }
        if key.loco == HumanLocomotionKind::Reload || self.gameplay_tick.combat.is_reloading() {
            return HumanAnimKey::new_crouched(stance, HumanLocomotionKind::Reload, key.crouched);
        }
        if key.loco == HumanLocomotionKind::Idle && self.gameplay_tick.current_input.aim_held {
            return HumanAnimKey::new_crouched(stance, HumanLocomotionKind::AlertAim, key.crouched);
        }
        HumanAnimKey::new_crouched(stance, key.loco, key.crouched)
    }

    pub(super) fn gameplay_human_clip(
        &mut self,
        actor: Option<ActorReferenceId>,
        frame: FrameKey,
        key: HumanAnimKey,
    ) -> Result<Option<AnimationSetKey>, String> {
        let effective = self.effective_player_anim_key(key);
        let clip = match actor {
            Some(actor) => {
                self.changed_human_clip(actor, frame, catalog_codes_for(effective).0, None)?
            }
            None => MotionClip::Catalog,
        };
        Ok(clip.or_catalog(|| {
            if effective.loco == HumanLocomotionKind::Reload {
                let item_id = (!self.gameplay_tick.weapons.holstered)
                    .then(|| self.gameplay_tick.weapons.active_item_id())
                    .filter(|&id| id != 0);
                if let Some(name) = reload_clip_name(effective.stance, item_id, effective.crouched)
                {
                    if let Some(set) = self.resolve_player_named_anim_clip(frame, name) {
                        return Some(set);
                    }
                }
            }
            self.resolve_player_anim_set(effective)
        }))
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
