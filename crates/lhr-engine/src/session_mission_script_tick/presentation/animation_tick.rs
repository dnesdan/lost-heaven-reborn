//! Host scheduling of the existing animation-machine and model ticks.
//! Only slots claimed by the person or entity script commands run here.
#![forbid(unsafe_code)]

use super::{
    frame_key, ActorReferenceId, ActorWorld, AnimationBinding, GameInlineState, ModelArena,
    ModelError, ModelKey,
};
use crate::actor_world::BaseActorState;
use crate::animation_blending::{self, AnimationTickBackend, AnimationTickTarget, AnimationTracks};
use crate::game_collision::GameCollision;
use crate::human_actor::HUMAN_ACTION_TRACK;

impl AnimationBinding {
    pub(super) fn tick(
        &self,
        arena: &mut ModelArena,
        actors: &mut ActorWorld,
        collision: &mut GameCollision,
        game: &mut GameInlineState,
        tracks: &AnimationTracks,
        dt_ms: u32,
    ) -> Result<bool, String> {
        // STOPANIM and ENEMY_STOP clear the entity's script flag. Retire
        // the old binding before advancing either the model or its track.
        let walking = if self.source == super::Playback::Entity {
            let entity = actors
                .entity(self.actor)
                .map_err(|e| format!("script animation owner: {e:?}"))?;
            if entity.script_flags() & crate::ai_entity_core::ESCRIPTF_ANIM == 0 {
                return Ok(false);
            }
            entity.game_init_state().script_walking != 0
        } else {
            false
        };
        let (base, human) = actors
            .human_animation_owners(self.actor)
            .map_err(|error| format!("script animation actor: {error:?}"))?;
        if base.frame_id() != Some(self.model)
            || human.animation_machine.owner() != Some(self.actor)
            || human.animation_machine.model() != Some(self.model)
        {
            return Ok(false);
        }
        let model = ModelKey(frame_key(arena, self.model)?);
        for (index, &set) in self.slots.iter().enumerate() {
            if set.is_some()
                && arena
                    .original_model_driver_animation_set(model, index as u32)
                    .map_err(model_error)?
                    != set
            {
                // A recorder or a different actor owner took over this model.
                return Ok(false);
            }
        }
        let mut backend = ActorAnimationTick {
            actor: self.actor,
            model,
            arena,
            base,
            displaced: human.weapon_displaced(),
            moved: false,
            turned: false,
        };
        let machine = human
            .animation_machine
            .playback_mut()
            .ok_or("script animation playback unavailable")?;
        // Hand the pose to city locomotion only after an actual step.
        // A queued or obstructed order keeps its loop. Release resets
        // extended playback too, so leave a live extension with its owner.
        if walking && !machine.ext_on && self.is_in_place_entity_loop(backend.arena, model, machine)
        {
            return Ok(false);
        }
        let flags = if animation_blending::is_active(machine) {
            animation_blending::animation_tick(machine, dt_ms, tracks.tracks(), &mut backend)
                .map_err(|error| format!("script animation machine Tick: {error:?}"))?
        } else {
            0
        };
        // ANIMTICK_END starts the human action transition in the last
        // 250 ms. Keep sampling the real track through its final key while
        // the host still owns these slots, unless a new command replaces it.
        let last_sample = flags & animation_blending::ANIMTICK_END != 0
            && tracks
                .tracks()
                .get(machine.track as usize)
                .is_some_and(|track| machine.track_time == track.length as u32);
        if backend.moved {
            human.runtime.pos = backend.base.pos();
            if game.get_player() == Some(self.actor) {
                game.set_player_pos(human.runtime.pos);
            }
        }
        if backend.turned {
            human.set_dir(backend.base.dir());
        }
        if backend.moved || backend.turned {
            backend
                .arena
                .update_frame(model.root())
                .map_err(model_error)?;
        }
        backend
            .arena
            .tick_blended_model_animation(model, dt_ms as i32)
            .map_err(|error| format!("script model Tick: {error:?}"))?;
        // This pose lands after locomotion. The base bone can move even on
        // an in-place clip. Publish it before the end transition or unbind.
        actors.sync_on_foot_collisions(arena, collision, self.actor)?;
        let human = actors
            .human_mut(self.actor)
            .map_err(|error| format!("script animation actor: {error:?}"))?;
        if self.source == super::Playback::Person
            && flags & animation_blending::ANIMTICK_END != 0
            && human.action_state() == HUMAN_ACTION_TRACK
        {
            human.finish_script_track()?;
        }
        if last_sample {
            return Ok(false);
        }
        if human
            .animation_machine()
            .playback()
            .is_some_and(animation_blending::is_active)
        {
            return Ok(true);
        }
        for (index, slot) in self.slots.iter().enumerate() {
            if slot.is_some()
                && arena
                    .original_model_animation_is_on(model, index as u32)
                    .map_err(model_error)?
            {
                return Ok(true);
            }
        }
        Ok(false)
    }
}

fn model_error(error: ModelError) -> String {
    format!("script animation model: {error:?}")
}

struct ActorAnimationTick<'a> {
    actor: ActorReferenceId,
    model: ModelKey,
    arena: &'a mut ModelArena,
    base: &'a mut BaseActorState,
    displaced: bool,
    moved: bool,
    turned: bool,
}

impl ActorAnimationTick<'_> {
    fn check_target(&self, target: AnimationTickTarget) -> Result<(), String> {
        if target != AnimationTickTarget::Actor(self.actor.identity()) {
            return Err("script animation target no longer matches its actor".into());
        }
        Ok(())
    }
}

impl AnimationTickBackend for ActorAnimationTick<'_> {
    type Error = String;

    fn model_anim_is_on(&self, slot: u32) -> Result<bool, String> {
        self.arena
            .original_model_animation_is_on(self.model, slot)
            .map_err(model_error)
    }

    fn model_stop_animation(&mut self, slot: u32) -> Result<(), String> {
        self.arena
            .stop_original_model_animation(self.model, slot)
            .map_err(model_error)
    }

    fn model_set_anim_blend(&mut self, slot: u32, blend: f32) -> Result<(), String> {
        self.arena
            .set_original_model_animation_blend(self.model, slot, blend)
            .map_err(model_error)
    }

    fn model_animation_set_end_time(&self, slot: u32) -> Result<Option<u32>, String> {
        let set = self
            .arena
            .original_model_driver_animation_set(self.model, slot)
            .map_err(model_error)?;
        set.map(|key| {
            self.arena
                .animation_sets()
                .get(key)
                .map(|set| set.end_time_ms() as u32)
                .map_err(|error| format!("script animation GetEndTime: {error:?}"))
        })
        .transpose()
    }

    fn model_anim_time(&self, slot: u32) -> Result<u32, String> {
        self.arena
            .original_model_animation_time(self.model, slot)
            .map(|time| time as u32)
            .map_err(model_error)
    }

    fn get_pos(&self, target: AnimationTickTarget) -> Result<[f32; 3], String> {
        self.check_target(target)?;
        Ok(self.base.pos())
    }

    fn set_pos(&mut self, target: AnimationTickTarget, pos: [f32; 3]) -> Result<(), String> {
        self.check_target(target)?;
        self.base.set_pos(pos);
        self.moved = true;
        self.arena
            .set_frame_position(self.model.root(), pos)
            .map_err(model_error)
    }

    fn set_dir(&mut self, target: AnimationTickTarget, dir: [f32; 3]) -> Result<(), String> {
        self.check_target(target)?;
        self.base.set_dir(dir);
        self.turned = true;
        self.arena
            .set_frame_direction(self.model.root(), dir, 0.0)
            .map_err(model_error)
    }

    fn model_update(&mut self) -> Result<(), String> {
        self.arena
            .update_frame(self.model.root())
            .map_err(model_error)
    }

    fn repair_displaced_weapon_if_needed(&mut self, actor: u32) -> Result<(), String> {
        self.check_target(AnimationTickTarget::Actor(actor))?;
        if self.displaced {
            return Err("extended animation requires the displaced weapon owner".into());
        }
        Ok(())
    }
}
