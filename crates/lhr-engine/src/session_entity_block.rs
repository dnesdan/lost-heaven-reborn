//! Immediate C_game::EntityBlock over the same owners as human GameInit.
//! The actor owns the AI word and the hidden bit. Only a recorder needs to
//! remember which owners it reached if playback is interrupted.
#![forbid(unsafe_code)]

use super::{
    add_frame_for_shadow_live, del_frame_for_shadow_live, ActorReferenceId, ActorWorld,
    DriverSceneOwner, FrameKey, FrameReferenceId, GameInitLists, MissionLoadSession, ModelArena,
    SceneResources, SessionHumanShadowOwners, SHADOW_TYPE_HUMAN,
};
use crate::actor_world::ActorWorldError;
use crate::ai_entity_combat::{ACTF_CUTSCENE_PLAY, ACTF_CUTSCENE_PLAYED};
use crate::ai_entity_core::{ESCRIPTF_HIDDEN, TALKF_SAID};
use crate::game_actor_lists::GameActorLists;
use crate::game_collision::GameCollision;
use crate::game_housekeeping::entity_block_order;
use crate::human_actor::{blob_log_clear, ACTOR_ENTITY};
use std::collections::VecDeque;

#[path = "session_entity_block/headroom.rs"]
mod headroom;

/// The frame arena is borrowed separately by the recorder and by C_program.
pub struct EntityBlockWorld<'a> {
    pub(crate) actors: &'a mut ActorWorld,
    pub(crate) recording:
        Option<crate::mission_load_session::recorded_animation::RecordedMotionOwners<'a>>,
    pub(crate) lists: &'a GameActorLists,
    pub(crate) game_lists: &'a mut GameInitLists,
    pub(crate) scene: Option<FrameReferenceId>,
    pub(crate) driver: &'a mut DriverSceneOwner,
    pub(crate) resources: &'a SceneResources,
    pub(crate) initialized: bool,
    pub(crate) collision: &'a mut GameCollision,
}

fn actor_error(error: ActorWorldError) -> String {
    format!("EntityBlock actor: {error:?}")
}

fn frame_key(arena: &ModelArena, frame: Option<FrameReferenceId>) -> Result<FrameKey, String> {
    let frame = frame.ok_or("EntityBlock: entity has no frame")?;
    let key = FrameKey(frame.identity());
    if arena.lookup_reference(key) != frame || arena.frame(key).is_err() {
        return Err(format!("EntityBlock: stale frame {frame:?}"));
    }
    Ok(key)
}

impl EntityBlockWorld<'_> {
    /// mafia-re 2a0d9f5 game/mission/C_program.cpp:6385-6392. Scripts never
    /// request a hide. Any wake can restore a previously hidden entity.
    pub(crate) fn script(&mut self, arena: &mut ModelArena, block: bool) -> Result<(), String> {
        self.visit(|owners, actor| {
            if block {
                owners.seat(actor)
            } else {
                owners.wake(arena, actor)
            }
        })
    }

    // mafia-re 2a0d9f5 game/mission/game.cpp:6504-6527. Test the live type
    // at each visit. A stale list entry interrupts only after the preceding
    // entities have already changed state.
    fn visit(
        &mut self,
        mut apply: impl FnMut(&mut Self, ActorReferenceId) -> Result<(), String>,
    ) -> Result<(), String> {
        let lists = self.lists;
        for &actor in entity_block_order(lists.active_actors(), lists.inactive_actors()) {
            if self.actors.actor_type_word(actor).map_err(actor_error)? == ACTOR_ENTITY {
                apply(self, actor)?;
            }
        }
        Ok(())
    }

    pub(crate) fn block_recording(
        &mut self,
        arena: &mut ModelArena,
        hide: bool,
        playing: impl Fn(ActorReferenceId) -> bool,
        held: &mut VecDeque<ActorReferenceId>,
    ) -> Result<(), String> {
        self.visit(|owners, actor| {
            owners.seat(actor)?;
            // The depth increment precedes every fallible visibility effect.
            held.push_back(actor);
            if hide {
                owners.hide(arena, actor, &playing)?;
            }
            Ok(())
        })
    }

    /// Release only this playback's acquired levels, including the prefix
    /// reached by a failed load. An actor destroyed meanwhile has no level
    /// left to release. Never transfer its wake to a newly spawned actor.
    pub(crate) fn release_recording(
        &mut self,
        arena: &mut ModelArena,
        held: &mut VecDeque<ActorReferenceId>,
    ) -> Result<(), String> {
        let lists = self.lists;
        let mut first_error = None;
        let mut release = |actor| {
            if matches!(
                self.actors.state(actor),
                Err(ActorWorldError::StaleActor(_))
            ) {
                return;
            }
            if let Err(error) = self.wake(arena, actor) {
                first_error.get_or_insert(error);
            }
        };
        // As in C_game::EntityBlock, shadow insertion follows the live
        // wake order, even after ChangeActState has moved an actor.
        for &actor in entity_block_order(lists.active_actors(), lists.inactive_actors()) {
            if let Some(index) = held.iter().position(|&id| id == actor) {
                held.remove(index);
                release(actor);
            }
        }
        // Host teardown can also interrupt after the lists were cleared.
        while let Some(actor) = held.pop_front() {
            release(actor);
        }
        first_error.map_or(Ok(()), Err)
    }

    // mafia-re 2a0d9f5 game/ai/jp_ai_entity.cpp:16962-16974.
    fn seat(&mut self, actor: ActorReferenceId) -> Result<(), String> {
        let (human, entity) = self
            .actors
            .human_and_entity_mut(actor)
            .map_err(actor_error)?;
        entity.block_ai();
        human.apply_do_breath();
        Ok(())
    }

    fn hide(
        &mut self,
        arena: &mut ModelArena,
        actor: ActorReferenceId,
        playing: &impl Fn(ActorReferenceId) -> bool,
    ) -> Result<(), String> {
        let base = self.actors.state(actor).map_err(actor_error)?;
        let frame = frame_key(arena, base.frame_id())?;
        if !arena
            .graph
            .frame_is_on(frame)
            .map_err(|e| format!("EntityBlock IsOn: {e:?}"))?
            || !base.alive()
            || base.act_flags() & (ACTF_CUTSCENE_PLAYED | ACTF_CUTSCENE_PLAY) != 0
            || playing(actor)
        {
            return Ok(());
        }
        let (human, entity) = self
            .actors
            .human_and_entity_mut(actor)
            .map_err(actor_error)?;
        entity.set_hidden_by_block(true);
        arena
            .set_frame_on(frame, 0)
            .map_err(|e| format!("EntityBlock hide: {e:?}"))?;
        del_frame_for_shadow_live(
            self.game_lists,
            frame,
            SHADOW_TYPE_HUMAN,
            &mut SessionHumanShadowOwners {
                arena,
                driver: self.driver,
                resources: self.resources,
                scene: None,
            },
        )?;
        human.runtime.shadow_frame = None;
        if let Some(voice) = human.runtime.voice {
            let sound = arena
                .sound(voice)
                .map_err(|e| format!("EntityBlock voice: {e:?}"))?;
            let id = sound.audio_id().clone();
            arena
                .set_frame_on(voice.frame(), 0)
                .map_err(|e| format!("EntityBlock voice frame: {e:?}"))?;
            arena
                .host_sound_backend()
                .map_err(|e| format!("EntityBlock audio: {e:?}"))?
                .audio
                .set_sound_playback(&id, false, true)
                .map_err(|e| format!("EntityBlock voice: {e}"))?;
        }
        Ok(())
    }

    // mafia-re 2a0d9f5 game/ai/jp_ai_entity.cpp:16978-16992. Visibility
    // belongs to the first wake, while ResetAfterBlock waits for the last.
    fn wake(&mut self, arena: &mut ModelArena, actor: ActorReferenceId) -> Result<(), String> {
        let entity = self.actors.entity_mut(actor).map_err(actor_error)?;
        entity.unblock_ai();
        if entity.script_flags() & ESCRIPTF_HIDDEN != 0 {
            let frame = frame_key(
                arena,
                self.actors.state(actor).map_err(actor_error)?.frame_id(),
            )?;
            arena
                .set_frame_on(frame, 1)
                .map_err(|e| format!("EntityBlock wake: {e:?}"))?;
            let human = self.actors.human_mut(actor).map_err(actor_error)?;
            if self.initialized && human.car().is_none() {
                let scene = MissionLoadSession::resolve_scene_reference(arena, &self.scene)
                    .map_err(|e| format!("EntityBlock scene: {e:?}"))?;
                human.runtime.shadow_frame = add_frame_for_shadow_live(
                    self.game_lists,
                    Some(frame),
                    SHADOW_TYPE_HUMAN,
                    SHADOW_TYPE_HUMAN,
                    None,
                    None,
                    &mut SessionHumanShadowOwners {
                        arena,
                        driver: self.driver,
                        resources: self.resources,
                        scene,
                    },
                )?;
            }
        }
        let (human, entity) = self
            .actors
            .human_and_entity_mut(actor)
            .map_err(actor_error)?;
        entity.set_hidden_by_block(false);
        if !entity.is_ai_blocked() {
            // mafia-re 2a0d9f5 game/ai/jp_ai_entity.cpp:1008-1013.
            let check_headroom =
                human.crouching() && !human.carrying_box() && !human.carrying_dead_body();
            let clear = if check_headroom {
                self.headroom_clear(arena, actor)?
            } else {
                false // Do_Crouched does not read the verdict on these paths.
            };
            let human = self.actors.human_mut(actor).map_err(actor_error)?;
            human.apply_do_crouched(false, clear);
            human.pose_null_rotate();
            blob_log_clear(&mut human.runtime.blob_log);
        }
        // mafia-re 2a0d9f5 game/ai/jp_ai_entity.cpp:16771-16775.
        let entity = self.actors.entity_mut(actor).map_err(actor_error)?;
        for slot in &mut entity.game_init_state_mut().talkman.slots {
            slot.flags &= !TALKF_SAID;
        }
        Ok(())
    }
}
