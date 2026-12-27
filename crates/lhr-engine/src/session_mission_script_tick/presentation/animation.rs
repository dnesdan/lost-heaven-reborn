//! Actor-scoped animation commands. The human owns the blend machine and
//! the model owns the actual animation sets. Session bindings only identify
//! slots to tick or unbind while the host is running scripts.
#![forbid(unsafe_code)]

use super::{
    frame_key, store_result, ExtendedParameter, FrameKey, FrameReferenceId, GameInlineState,
    IndicatorsState, MissionLoadSession, ModelArena, PresentationOwners, RuntimeView,
    ScriptPresentationWorld,
};
use crate::actor_world::ActorWorld;
use crate::animation_blending::{self, SetAnimBackend, SetAnimParams};
use crate::animation_set_store::AnimationSetKey;
use crate::human_actor::{ACTOR_ENTITY, ACTOR_PLAYER};
use crate::mission_load_session::actors_game_init::SessionSetAnimBackend;
use crate::model_loading::{ModelError, ModelKey};
use crate::script_scheduler::ActorReferenceId;

#[path = "animation_tick.rs"]
mod tick;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Playback {
    Person,
    Entity,
}

pub(super) struct AnimationBinding {
    source: Playback,
    actor: ActorReferenceId,
    model: FrameReferenceId,
    slots: [Option<AnimationSetKey>; 2],
    running: bool,
}

// mafia-re 2a0d9f5 game/mission/C_program.cpp:4119-4132.
pub(super) fn change_anim(
    actors: &mut ActorWorld,
    actor: ActorReferenceId,
    parameter: Option<&ExtendedParameter>,
) -> Result<(), String> {
    if actors
        .actor_type_word(actor)
        .map_err(|error| format!("ENEMY_CHANGEANIM owner: {error:?}"))?
        != ACTOR_ENTITY
    {
        return Ok(());
    }
    let Some(ExtendedParameter::EnemyChangeAnim { primary, secondary }) = parameter else {
        return Err("ENEMY_CHANGEANIM parameters unavailable".into());
    };
    actors
        .human_mut(actor)
        .map_err(|error| format!("ENEMY_CHANGEANIM human: {error:?}"))?
        .change_anim(primary, secondary)
}

// mafia-re 2a0d9f5 game/mission/C_program.cpp:4133-4148. The live
// register may alias the program actor, another entity or the player.
pub(super) fn human_change_anim(
    actors: &mut ActorWorld,
    actor: ActorReferenceId,
    parameter: Option<&ExtendedParameter>,
) -> Result<(), String> {
    let kind = actors
        .actor_type_word(actor)
        .map_err(|error| format!("HUMAN_CHANGEANIM actor: {error:?}"))?;
    if !matches!(kind, ACTOR_PLAYER | ACTOR_ENTITY) {
        return Ok(());
    }
    let Some(ExtendedParameter::HumanChangeAnim {
        primary, secondary, ..
    }) = parameter
    else {
        return Err("HUMAN_CHANGEANIM parameters unavailable".into());
    };
    actors
        .human_mut(actor)
        .map_err(|error| format!("HUMAN_CHANGEANIM human: {error:?}"))?
        .change_anim(primary, secondary)
}

impl PresentationOwners<'_> {
    // mafia-re 2a0d9f5 game/mission/C_program.cpp:4542-4551,
    // game/actors/C_human.cpp:5393-5402. Dead actors only enter STAND.
    pub(super) fn stop_anim(
        &mut self,
        world: ScriptPresentationWorld<'_>,
        actor: ActorReferenceId,
    ) -> Result<(), String> {
        let kind = world
            .actors
            .actor_type_word(actor)
            .map_err(|error| format!("PERSON_STOPANIM actor: {error:?}"))?;
        if !matches!(kind, ACTOR_PLAYER | ACTOR_ENTITY) {
            return Ok(());
        }
        let human = world
            .actors
            .human_mut(actor)
            .map_err(|error| format!("PERSON_STOPANIM human: {error:?}"))?;
        human.apply_do_stop_anim();
        if !human.alive() {
            return Ok(());
        }
        // The host's normal locomotion pass can resume once this script
        // releases its own slots. A later recorder binding still owns its set.
        let bindings = &mut self.state.animations;
        if let Some(i) = bindings.iter().position(|binding| binding.actor == actor) {
            bindings[i].release(world.arena, world.actors)?;
            bindings.swap_remove(i);
        }
        Ok(())
    }

    // mafia-re 2a0d9f5 game/mission/C_program.cpp:4527-4541 and
    // game/actors/C_human.cpp:7655-7673. Preserve the reset prefix even
    // on a later animation cache or host failure.
    pub(super) fn play_anim(
        &mut self,
        world: ScriptPresentationWorld<'_>,
        game: &GameInlineState,
        indicators: Option<&mut IndicatorsState>,
        actor: ActorReferenceId,
        fields: RuntimeView<'_>,
        source: Playback,
    ) -> Result<(), String> {
        let kind = world
            .actors
            .actor_type_word(actor)
            .map_err(|error| format!("PLAYANIM actor: {error:?}"))?;
        let (name, result_reg, simple, load_track) = match source {
            Playback::Person => {
                if !matches!(kind, ACTOR_PLAYER | ACTOR_ENTITY) {
                    return Ok(());
                }
                let Some(ExtendedParameter::PersonPlayAnim {
                    name,
                    result_reg,
                    simple,
                    load_track,
                    ..
                }) = fields.extended()
                else {
                    return Err("PERSON_PLAYANIM parameters unavailable".into());
                };
                (name.as_ref(), *result_reg, *simple, *load_track)
            }
            Playback::Entity => {
                if kind != ACTOR_ENTITY {
                    return Err("ENEMY_PLAYANIM owner is not an entity".into());
                }
                let (name, register, simple) = fields.entity_animation()?;
                (name, register, simple, true)
            }
        };
        let (base, human) = world
            .actors
            .human_animation_owners(actor)
            .map_err(|error| format!("PLAYANIM human: {error:?}"))?;
        if source == Playback::Person {
            human.prepare_script_animation();
            if game.get_player() == Some(actor) {
                indicators
                    .ok_or("PERSON_PLAYANIM: mafiaIndicators unavailable")?
                    .remove_flags(crate::indicators::INDF_THIEF);
            }
        } else {
            // mafia-re 2a0d9f5 game/ai/jp_ai_entity.cpp:9907-9921.
            // GAME RVAs 0x11ff6d, 0x11ff73. The entity targets the two
            // inherited human timers directly, preserving movement and stance.
            human.runtime.idle_time = -1;
            human.runtime.breath_time = -1;
        }
        let machine = &mut human.animation_machine;
        if machine.owner() != Some(actor) || machine.playback().is_none() {
            return Err("PLAYANIM: actor animation machine is not initialized".into());
        }
        let Some(reference) = machine.model() else {
            // SetAnim's null-model early return and GetActiveAnimTime's
            // null-model zero length, on an initialized machine.
            if source == Playback::Person {
                human.select_animation_track();
            }
            return store_result(fields, result_reg, 0);
        };
        if base.frame_id() != Some(reference) {
            return Err("PLAYANIM: animation model no longer belongs to the actor".into());
        }
        let key = frame_key(world.arena, reference)?;
        let model = world
            .arena
            .model_by_root(key)
            .map_err(|error| format!("PLAYANIM model: {error:?}"))?;
        let playback = machine.playback_mut().ok_or("PLAYANIM: missing playback")?;
        let bindings = &mut self.state.animations;
        let index = if let Some(index) = bindings.iter().position(|binding| binding.actor == actor)
        {
            if bindings[index].model != reference {
                return Err("PLAYANIM: previous animation belongs to another model".into());
            }
            index
        } else {
            if bindings.iter().any(|binding| binding.model == reference) {
                return Err("PLAYANIM: model already controlled by another actor".into());
            }
            bindings.push(AnimationBinding {
                source,
                actor,
                model: reference,
                slots: [None; 2],
                running: false,
            });
            bindings.len() - 1
        };
        let binding = &mut bindings[index];
        binding.source = source;
        binding.running = false;
        let installation = self.installation;
        let mut backend = SessionSetAnimBackend {
            model,
            script_slots: Some(&mut binding.slots),
            arena: world.arena,
            caches: self.caches,
            cache_memory: self.cache_memory,
            installation,
            ls3df_loading_anim: self.loading_anim,
            host_message_pump: self.pump,
        };
        let params = SetAnimParams {
            stop_blended: false,
            equal_time: false,
            once: simple,
            speed: 4.0,
            start: 0.0,
            use_track: true,
            load_track,
            scale: None,
            keep_track: true,
            id: u32::MAX,
        };
        animation_blending::set_anim(
            playback,
            name,
            params,
            self.tracks,
            &mut |path| {
                installation
                    .read_optional_original_path(path)
                    .map_err(|error| format!("{path}: {error:?}"))
            },
            &mut backend,
        )
        .map_err(|error| format!("PLAYANIM SetAnim: {error:?}"))?;
        let slot = playback.anim_index;
        let active_model = playback.model;
        let on_track = playback.track != -1;
        if source == Playback::Person {
            human.select_animation_track();
        }
        // GetActiveAnimTime rereads the currently bound set even after
        // a cache miss. The entity skips both reads for an absent result.
        let needs_length =
            source == Playback::Person || (0..*fields.float_count as i32).contains(&result_reg);
        let length = if needs_length {
            let end = backend
                .model_animation_set_end_time(slot)?
                .map(|end| end as u32);
            let time = if end.is_some() {
                backend.model_anim_time(slot)? as u32
            } else {
                0
            };
            Some(animation_blending::get_active_anim_time(active_model, end, time).1)
        } else {
            None
        };
        binding.running = on_track || binding.slots.iter().any(Option::is_some);
        if !binding.running {
            bindings.swap_remove(index);
        }
        let Some(length) = length else { return Ok(()) };
        match source {
            Playback::Person => store_result(fields, result_reg, length as i32),
            // GAME RVA 0x11ffc1 zero-extends the unsigned length before FILD.
            Playback::Entity => store_result(fields, result_reg, length),
        }
    }
}

impl AnimationBinding {
    fn is_in_place_entity_loop(
        &self,
        arena: &ModelArena,
        model: ModelKey,
        playback: &animation_blending::AnimationMachine,
    ) -> bool {
        if self.source != Playback::Entity || playback.track != -1 || playback.prev_track != -1 {
            return false;
        }
        // SetAnim leaves anim0_once untouched on its first slot. Read the
        // live controller mode (mafia-re 2a0d9f5 game/actors/C_animations.cpp:333-346).
        let slot = playback.anim_index;
        let Some(&Some(set)) = self.slots.get(slot as usize) else {
            return false;
        };
        arena
            .original_model_driver_animation_set(model, slot)
            .is_ok_and(|bound| bound == Some(set))
            && arena
                .original_model_animation_options(model, slot)
                .is_ok_and(|mode| mode == animation_blending::I3DANIMOP_LOOP as i32)
    }

    fn release(&mut self, arena: &mut ModelArena, actors: &mut ActorWorld) -> Result<(), String> {
        let root = FrameKey(self.model.identity());
        if !matches!(arena.frame(root), Err(ModelError::UnknownFrame(_))) {
            let model = ModelKey(frame_key(arena, self.model)?);
            for (slot, expected) in self.slots.iter_mut().enumerate() {
                let Some(set) = *expected else { continue };
                let slot = slot as u32;
                // A recorder or another host may already have rebound the slot.
                if arena
                    .original_model_driver_animation_set(model, slot)
                    .map_err(|error| {
                        format!("script animation release GetAnimationSet: {error:?}")
                    })?
                    == Some(set)
                {
                    arena
                        .stop_original_model_animation(model, slot)
                        .map_err(|error| format!("script animation stop: {error:?}"))?;
                    let result = arena
                        .set_model_animation_set_host(model, None, slot, 0.0, 0)
                        .map_err(|error| format!("script animation detach: {error:?}"))?;
                    if result != 0 {
                        return Err(format!(
                            "script animation detach slot {slot} failed ({result:#x})"
                        ));
                    }
                }
                *expected = None;
            }
        }
        if let Ok(human) = actors.human_mut(self.actor) {
            let machine = &mut human.animation_machine;
            if machine.model() == Some(self.model) && machine.owner() == Some(self.actor) {
                if let Some(playback) = machine.playback_mut() {
                    animation_blending::reset_machine(playback);
                }
            }
        }
        Ok(())
    }
}

impl MissionLoadSession {
    fn script_animation(&self, frame: FrameKey) -> Option<&AnimationBinding> {
        let model = self.arena.lookup_reference(frame);
        self.script_presentation
            .animations
            .iter()
            .find(|binding| binding.running && binding.model == model)
    }

    pub(in crate::mission_load_session) fn script_controls_animation(
        &self,
        frame: FrameKey,
    ) -> bool {
        self.script_animation(frame).is_some()
    }

    /// Retire the dying actor's script controller before the death pose
    /// takes its slots. Another actor's playback stays in the tick list.
    pub(in crate::mission_load_session) fn release_actor_script_animation(
        &mut self,
        actor: ActorReferenceId,
    ) -> Result<(), String> {
        let bindings = &mut self.script_presentation.animations;
        if let Some(index) = bindings.iter().position(|binding| binding.actor == actor) {
            // A failed detach leaves the binding for terminal cleanup,
            // but the script must never advance a dead actor's old loop.
            bindings[index].running = false;
            let actors = &mut self
                .loader
                .as_mut()
                .ok_or("missing animation world")?
                .content
                .actors
                .world;
            bindings[index].release(&mut self.arena, actors)?;
            bindings.swap_remove(index);
        }
        Ok(())
    }

    /// mafia-re 2a0d9f5 game/ai/jp_ai_entity.cpp:7845-7851,11724-11734,
    /// game/actors/C_human.h:1180-1185 and game/actors/C_animations.h:89-92.
    /// An ordinary blend slot is independent of the extended readiness gate.
    /// The host still reserves PERSON playback, one-shots and both position
    /// tracks. An in-place entity loop has no end for a move, look or
    /// fire order to wait on. The host can advance those orders while
    /// the ordinary loop is still playing.
    pub(in crate::mission_load_session) fn animation_holds_order(
        &self,
        actor: ActorReferenceId,
        frame: FrameKey,
    ) -> bool {
        let binding = self.script_animation(frame);
        let Some(human) = self
            .loader()
            .and_then(|loader| loader.content.actors.world.human(actor).ok())
        else {
            return binding.is_some();
        };
        let machine = human.animation_machine();
        let Some(playback) = machine.playback() else {
            return binding.is_some();
        };
        if playback.ext_on && playback.ext_blocks_ready {
            return true;
        }
        binding.is_some_and(|binding| {
            binding.actor != actor
                || machine.owner() != Some(actor)
                || machine.model() != Some(binding.model)
                || !binding.is_in_place_entity_loop(&self.arena, ModelKey(frame), playback)
        })
    }

    pub(super) fn tick_script_animations(&mut self, dt_ms: u32) -> Result<(), String> {
        if self.script_presentation.animations.is_empty() {
            return Ok(());
        }
        let actors = &mut self
            .loader
            .as_mut()
            .ok_or("script animation actors unavailable")?
            .content
            .actors
            .world;
        let bindings = &mut self.script_presentation.animations;
        let mut index = 0;
        while let Some(binding) = bindings.get_mut(index) {
            // PlayStep ticks both model channels, including an outgoing
            // script loop. A later SetAnimation gives the clock back.
            if self
                .gameplay_tick
                .cutscene_host
                .advances_model_clock(&self.arena, FrameKey(binding.model.identity()))
            {
                index += 1;
                continue;
            }
            if binding.running
                && !binding.tick(
                    &mut self.arena,
                    actors,
                    &mut self.collision,
                    &mut self.game_inline,
                    &self.animation_tracks,
                    dt_ms,
                )?
            {
                binding.release(&mut self.arena, actors)?;
                bindings.swap_remove(index);
                continue;
            }
            index += 1;
        }
        Ok(())
    }

    pub(super) fn release_script_animations(&mut self) -> Result<(), String> {
        while let Some(binding) = self.script_presentation.animations.last_mut() {
            let actors = &mut self
                .loader
                .as_mut()
                .ok_or("script animation actors unavailable")?
                .content
                .actors
                .world;
            binding.release(&mut self.arena, actors)?;
            self.script_presentation.animations.pop();
        }
        Ok(())
    }
}
