//! CT_DIFF_FRAME_ACTOR and CT_DIFF_ACTOR run outside the issuer's VM lease.
#![forbid(unsafe_code)]

use super::*;
use crate::actor_world::{set_frame_actor, ActorVtable};

pub(super) struct PendingActor {
    pub(super) actor: ActorReferenceId,
    pub(super) game_init: bool,
}

impl MissionLoadSession {
    pub(super) fn load_existing_frame_actor(
        &mut self,
        scene: SceneKey,
        chunk: &mut DiffChunkReader<'_>,
    ) -> Result<(), String> {
        let name = chunk.read_name().map_err(detail)?;
        let Some(frame) = self.difference_frame(scene, name)? else {
            return Ok(());
        };
        // The type word is read only after the name resolves to an empty slot.
        if self.difference_frame_actor(frame)?.is_none() {
            self.load_difference_actor(scene, frame, chunk, false)?;
        }
        Ok(())
    }

    pub(super) fn load_difference_actor(
        &mut self,
        scene: SceneKey,
        frame: FrameKey,
        chunk: &mut DiffChunkReader<'_>,
        frame_actor: bool,
    ) -> Result<(), String> {
        let file_type = chunk.read_u32().map_err(detail)?;
        // A second frame-actor record has no independent teardown slot.
        // Do not overwrite the first live binding on malformed input.
        if let Some(actor) = self.difference_frame_actor(frame)? {
            return Err(format!(
                "difference actor slot already belongs to {actor:?}"
            ));
        }
        let kind = match (frame_actor, file_type) {
            (true, 2) => 27,
            (_, 1 | 4 | 5 | 27 | 33) => file_type,
            _ => return Err(format!("unsupported difference actor type {file_type}")),
        };
        let content = &mut self
            .loader
            .as_mut()
            .ok_or("missing difference actor owner")?
            .content;
        let (world, memory) = content.script_actor_owners();
        let actor = world
            .create_actor(kind, memory.ok_or("difference actor factory unavailable")?)
            .map_err(detail)?
            .ok_or_else(|| format!("could not create difference actor {kind}"))?;
        self.differences.pending_actor = Some(PendingActor {
            actor,
            game_init: false,
        });
        let reference = self.arena.lookup_reference(frame);
        if !content
            .init_setup_actor(actor, reference, &mut self.arena, &self.installation)
            .map_err(detail)?
        {
            self.differences.pending_actor = None;
            return content.release_diff_actor(actor, &mut self.arena);
        }
        // GAME 0x5af54d..0x5af638. Publish the binding before LoadData,
        // so owner and frame queries in embedded sources resolve immediately.
        let record = match get_frame_actor(&self.arena, frame)? {
            Some(slot) => {
                self.arena
                    .set_actor_data_record(slot, Some(actor))
                    .map_err(detail)?;
                slot
            }
            None => self
                .arena
                .create_actor_data_record(Some(actor))
                .map_err(detail)?,
        };
        set_frame_actor(&mut self.arena, frame, Some(record))?;
        if frame_actor {
            content.load_diff_actor_data(
                actor,
                file_type,
                chunk.remaining_slice(),
                &mut self.arena,
                self.startup_patches.table(),
            )?;
        }
        self.differences.pending_actor.as_mut().unwrap().game_init = true;
        match content.actors.world.state(actor).map_err(detail)?.vtable {
            ActorVtable::Base | ActorVtable::ActorShot => {
                content
                    .actors
                    .world
                    .base_game_init(&mut self.arena, scene, actor)?
            }
            ActorVtable::Entity => {
                self.entity_game_init_in_session(scene, actor)?;
            }
            ActorVtable::Detector => {
                self.detector_game_init_in_session(scene, actor)?;
            }
            ActorVtable::Car => {
                self.car_game_init_in_session(scene, actor)?;
            }
            class => return Err(format!("unsupported difference GameInit for {class:?}")),
        }
        self.actor_lists.add_new_actor_to_active(actor);
        let (world, memory) = self
            .loader
            .as_mut()
            .ok_or("lost difference actor owner")?
            .content
            .script_actor_owners();
        world
            .add_actor(
                Some(actor),
                true,
                memory.ok_or("difference actor collection unavailable")?,
            )
            .map_err(detail)?;
        if !frame_actor {
            self.game_lists.diff_actors.push(actor);
        }
        world
            .state_mut_inner(actor)
            .map_err(detail)?
            .set_not_saved(true);
        self.differences.pending_actor = None;
        Ok(())
    }

    pub(super) fn retire_difference_actor(
        &mut self,
        actor: ActorReferenceId,
        game_init: bool,
    ) -> Result<(), String> {
        let content = &mut self
            .loader
            .as_mut()
            .ok_or("missing difference actor owner")?
            .content;
        let world = &mut content.actors.world;
        let state = world.state(actor).map_err(detail)?;
        let frame = state.frame;
        let class = state.vtable;
        if game_init {
            self.actor_lists.remove_actor(actor);
            world.invalidate_weapon_links(actor)?;
            match class {
                ActorVtable::Base | ActorVtable::ActorShot => {
                    world.base_game_done(&mut self.arena, actor)?
                }
                ActorVtable::Entity => self.entity_game_done_in_session(actor)?,
                ActorVtable::Detector => self.detector_game_done_in_session(actor)?,
                ActorVtable::Car => self.car_game_done_in_session(actor)?,
                _ => return Err(format!("unsupported difference GameDone for {class:?}")),
            }
        }
        // The slot existed at GameInit, so base GameDone does not own it.
        // Never retire a replacement that now occupies the same frame.
        if let Some(reference) = frame {
            let key = live_frame_key(&self.arena, reference)?;
            if self.difference_frame_actor(key)? == Some(actor) {
                set_frame_actor(&mut self.arena, key, None)?;
            }
        }
        let content = &mut self
            .loader
            .as_mut()
            .ok_or("lost difference actor owner")?
            .content;
        content.actors.world.unload_actor(Some(actor));
        content.release_diff_actor(actor, &mut self.arena)
    }
}
