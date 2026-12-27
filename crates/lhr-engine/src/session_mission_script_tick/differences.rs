//! Synchronous C_game difference loading over the selected live scene.
//! mafia-re 2a0d9f5 game/mission/game.cpp:3989-4208,4227-4322. Load order,
//! frame dispatch and actor binding checked against GAME RVA 0x1ae480,
//! 5056 bytes, REA ev_07a02d27fdb0faa80eb39b7d130ba7df22765e54b19073da97669f6c435920a7.
#![forbid(unsafe_code)]

use super::{push_capped, MissionLoadSession, MissionScriptTickState};
use crate::actor_world::{get_frame_actor, live_frame_key};
use crate::frame_lookup::MAX_LOOKUP_VISITS;
use crate::frame_transform::{FrameKey, FrameKind};
use crate::game_housekeeping::{
    DiffChunkReader, CT_DIFF, CT_DIFF_ACTOR, CT_DIFF_FRAME, CT_DIFF_FRAME_ACTOR, CT_DIFF_PROGRAMS,
};
use crate::scene_ownership::SceneKey;
use crate::script_scheduler::ActorReferenceId;

#[path = "differences/actors.rs"]
mod actors;
#[path = "differences/frames.rs"]
mod frames;

/// The published lists are GameInitLists and the content owner's programs.
/// Only creator references that have not yet transferred need separate storage.
#[derive(Default)]
pub(in crate::mission_load_session) struct DifferenceState {
    scene: Option<SceneKey>,
    pending_frame: Option<FrameKey>,
    pending_actor: Option<actors::PendingActor>,
    clearing: bool,
}

fn detail(error: impl std::fmt::Debug) -> String {
    format!("{error:?}")
}

impl MissionLoadSession {
    pub(super) fn load_script_differences(
        &mut self,
        state: &mut MissionScriptTickState,
        command: crate::original_program::ScriptLoadDifferences,
    ) -> Result<(), String> {
        let world = &self
            .loader
            .as_ref()
            .ok_or("LOADDIFFERENCES missing actor world")?
            .content
            .actors
            .world;
        let program =
            super::actor_embedded_program(world, command.issuer, super::ActorProgramKind::Detector)
                .ok_or("LOADDIFFERENCES lost detector program")?;
        let path = command.path(program).map_err(detail)?;
        let name = std::str::from_utf8(path)
            .map_err(|_| "LOADDIFFERENCES invalid path encoding")?
            .to_owned();
        self.apply_difference_file(&name)
            .map_err(|e| format!("LOADDIFFERENCES {name:?}: {e}"))?;
        if !state.requested_diff_paths.contains(&name) {
            push_capped(&mut state.requested_diff_paths, name);
        }
        Ok(())
    }

    fn apply_difference_file(&mut self, name: &str) -> Result<(), String> {
        // The previous set is retired even when opening the replacement fails.
        self.clear_script_differences()?;
        if !self.game_lists.diff_frames.is_empty()
            || !self.game_lists.diff_actors.is_empty()
            || !self.game_inline.diff_programs().is_empty()
        {
            return Err("unbound difference list owner".into());
        }
        let scene = self.scene().map_err(detail)?.ok_or("no selected scene")?;
        let bytes = self
            .installation
            .read_optional_original_path(&format!("diff\\{name}"))
            .map_err(|e| format!("open: {e}"))?
            .ok_or("difference file not found")?;
        let mut chunk = DiffChunkReader::new(&bytes);
        let root = chunk
            .r_ascend()
            .map_err(|e| format!("root at byte 0: {e:?}"))?;
        if root != CT_DIFF {
            return Err(format!("expected CT_DIFF at byte 0, found {root}"));
        }
        self.differences.scene = Some(scene);
        let mut last_frame = None;
        // Some archives have unused bytes outside the declared root.
        while chunk.size() != 0 {
            let offset = chunk.position();
            let tag = chunk
                .r_ascend()
                .map_err(|e| format!("chunk at byte {offset}: {e:?}"))?;
            let result = match tag {
                CT_DIFF_FRAME => self
                    .load_difference_frame(scene, &mut chunk)
                    .map(|key| last_frame = Some(key)),
                CT_DIFF_FRAME_ACTOR => match last_frame {
                    Some(frame) => self.load_difference_actor(scene, frame, &mut chunk, true),
                    None => Ok(()),
                },
                CT_DIFF_ACTOR => self.load_existing_frame_actor(scene, &mut chunk),
                CT_DIFF_PROGRAMS => self.difference_programs(Some(&mut chunk)),
                _ => Ok(()), // Descend skips unrelated chunks.
            };
            result.map_err(|e| {
                format!(
                    "chunk {tag} at byte {offset}, cursor {}: {e}",
                    chunk.position()
                )
            })?;
            chunk.descend();
        }
        Ok(())
    }

    fn difference_frame(&self, scene: SceneKey, name: &[u8]) -> Result<Option<FrameKey>, String> {
        self.arena
            .scene_find_frame(scene, Some(name), 0xffff, MAX_LOOKUP_VISITS)
            .map_err(detail)
    }

    fn difference_frame_actor(&self, frame: FrameKey) -> Result<Option<ActorReferenceId>, String> {
        match get_frame_actor(&self.arena, frame)? {
            Some(slot) => self.arena.actor_data_record(slot).map_err(detail),
            None => Ok(None),
        }
    }

    /// GAME 0x5af860. An interrupted destructive callback is never replayed.
    pub(in crate::mission_load_session) fn clear_script_differences(
        &mut self,
    ) -> Result<(), String> {
        let Some(scene) = self.differences.scene else {
            return Ok(());
        };
        if self.differences.clearing {
            return Err("ClearDiffData already interrupted".into());
        }
        self.differences.clearing = true;
        if let Some(pending) = self.differences.pending_actor.take() {
            self.retire_difference_actor(pending.actor, pending.game_init)?;
        }
        if let Some(frame) = self.differences.pending_frame.take() {
            if self.arena.state(frame).map_err(detail)?.kind == FrameKind::Light {
                self.arena.release_light_sectors(frame).map_err(detail)?;
            }
            self.arena.release(frame).map_err(detail)?;
        }
        while let Some(&actor) = self.game_lists.diff_actors.last() {
            self.retire_difference_actor(actor, true)?;
            self.game_lists.diff_actors.pop();
        }
        while let Some(&reference) = self.game_lists.diff_frames.last() {
            let frame = live_frame_key(&self.arena, reference)?;
            if let Some(actor) = self.difference_frame_actor(frame)? {
                self.retire_difference_actor(actor, true)?;
            }
            self.free_difference_placements(frame)?;
            match self.arena.state(frame).map_err(detail)?.kind {
                FrameKind::Light => self.arena.release_light_sectors(frame).map_err(detail)?,
                FrameKind::Model => {
                    let loader = self.loader.as_mut().ok_or("missing mission model list")?;
                    super::presentation::remove_model(&mut loader.anim_models, frame);
                }
                _ => {}
            }
            self.arena
                .scene_delete_frame(scene, frame)
                .map_err(detail)?;
            self.game_lists.diff_frames.pop();
        }
        self.difference_programs(None)?;
        self.differences = DifferenceState::default();
        Ok(())
    }

    fn free_difference_placements(&mut self, root: FrameKey) -> Result<(), String> {
        let mut stack = vec![root];
        while let Some(frame) = stack.pop() {
            let records = &mut self.game_lists.frame_placements;
            if records.is_empty() {
                break;
            }
            let reference = self.arena.lookup_reference(frame);
            if let Some(at) = records.iter().rposition(|entry| entry.frame() == reference) {
                records.swap_remove(at);
            }
            for index in 0..self.arena.graph.frame_child_count(frame).map_err(detail)? {
                if let Some(child) = self.arena.child_at(frame, index as i32).map_err(detail)? {
                    stack.push(child);
                }
            }
        }
        Ok(())
    }
}
