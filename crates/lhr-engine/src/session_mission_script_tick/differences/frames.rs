//! Ordered frame effects of CT_DIFF_FRAME (GAME 0x5ae6c1..0x5af54c).
#![forbid(unsafe_code)]

use super::*;
use crate::game_housekeeping::{
    FRAME_TYPE_DUMMY, FRAME_TYPE_LIGHT, FRAME_TYPE_MODEL, FRAME_TYPE_SOUND,
};
use crate::model_loading::ModelKey;
use crate::native_transform::SQuat;
use crate::scene_ownership::SectorKey;

impl MissionLoadSession {
    fn create_difference_frame(&mut self, scene: SceneKey, kind: i32) -> Result<FrameKey, String> {
        let frame = match kind {
            FRAME_TYPE_DUMMY => self
                .driver
                .create_dummy_frame(&mut self.arena, &self.resources, scene)
                .map_err(detail)?,
            FRAME_TYPE_LIGHT => self
                .driver
                .create_light_frame(&mut self.arena, &self.resources, scene)
                .map_err(detail)?,
            FRAME_TYPE_MODEL => self
                .driver
                .create_model_frame(&mut self.arena, &self.resources, scene)
                .map_err(detail)?
                .root(),
            FRAME_TYPE_SOUND => self
                .driver
                .create_sound_frame(&mut self.arena, &self.resources, scene)
                .map_err(|failure| {
                    self.differences.pending_frame = failure.frame.map(|key| key.frame());
                    detail(failure.error)
                })?
                .frame(),
            _ => return Err(format!("unsupported difference frame type {kind}")),
        };
        self.differences.pending_frame = Some(frame);
        Ok(frame)
    }

    pub(super) fn load_difference_frame(
        &mut self,
        scene: SceneKey,
        chunk: &mut DiffChunkReader<'_>,
    ) -> Result<FrameKey, String> {
        let kind = chunk.read_i32().map_err(detail)?;
        let pos = chunk.read_vec3().map_err(detail)?;
        let scale = chunk.read_vec3().map_err(detail)?;
        let rot = SQuat {
            wxyz: chunk.read_quat().map_err(detail)?,
        };
        let name = chunk.read_name().map_err(detail)?;
        let existing = self.difference_frame(scene, name)?;
        let frame = match existing {
            Some(frame) => {
                if let Some(actor) = self.difference_frame_actor(frame)? {
                    return Err(format!(
                        "frame {:?} already belongs to {actor:?}",
                        String::from_utf8_lossy(name)
                    ));
                }
                // Scene::AddFrame moves an existing member. A second list
                // entry would have no corresponding reference for deletion.
                if self
                    .game_lists
                    .diff_frames
                    .contains(&self.arena.lookup_reference(frame))
                {
                    return Err(format!(
                        "duplicate difference frame {:?}",
                        String::from_utf8_lossy(name)
                    ));
                }
                frame
            }
            None => self.create_difference_frame(scene, kind)?,
        };
        self.arena.set_frame_position(frame, pos).map_err(detail)?;
        self.arena
            .graph
            .assign_scale(frame, scale)
            .map_err(detail)?;
        self.arena
            .graph
            .assign_rotation(frame, rot)
            .map_err(detail)?;
        if self.arena.state(frame).map_err(detail)?.kind == FrameKind::Model {
            self.arena
                .rename_original_model(ModelKey(frame), Some(name))
                .map_err(detail)?;
        } else {
            self.arena
                .set_frame_name(frame, Some(name))
                .map_err(detail)?;
        }
        let parent_name = chunk.read_name().map_err(detail)?;
        let parent = match self.difference_frame(scene, parent_name)? {
            Some(key) => key,
            None => self
                .arena
                .scene_primary_sector(scene)
                .map_err(detail)?
                .frame(),
        };
        self.arena
            .link_frame(frame, Some(parent), 0)
            .map_err(detail)?;
        // A reused frame dispatches by its actual class. Native Open status
        // codes are ignored here; a failed host callback still interrupts.
        match self.arena.state(frame).map_err(detail)?.kind {
            FrameKind::Model => {
                let path = chunk.read_name().map_err(detail)?;
                self.caches
                    .open_static_model(
                        &mut self.arena,
                        &self.installation,
                        ModelKey(frame),
                        path,
                        &mut self.cache_memory,
                    )
                    .map_err(|e| format!("model {:?}: {e:?}", String::from_utf8_lossy(path)))?;
            }
            FrameKind::Sound => self.load_difference_sound(frame, chunk)?,
            FrameKind::Light => self.load_difference_light(scene, frame, chunk)?,
            _ => {}
        }
        self.game_lists
            .diff_frames
            .push(self.arena.lookup_reference(frame));
        if let Err(error) = self.arena.scene_add_frame(scene, frame) {
            // Host admission can refuse the transfer. Only the creator
            // remains responsible for a new frame in that case.
            self.game_lists.diff_frames.pop();
            return Err(format!("Scene::AddFrame: {error:?}"));
        }
        if existing.is_none() {
            self.arena.release(frame).map_err(detail)?;
            self.differences.pending_frame = None;
        }
        Ok(frame)
    }

    fn load_difference_sound(
        &mut self,
        frame: FrameKey,
        chunk: &mut DiffChunkReader<'_>,
    ) -> Result<(), String> {
        let key = self.arena.sound_key(frame).map_err(detail)?;
        let path = chunk.read_name().map_err(detail)?;
        // mafia-re 2a0d9f5 game/mission/game.cpp:4056-4085, checked against
        // GAME RVA 0x1aeed7..0x1af377. A zero-length name still enters Open.
        // A negative HRESULT rejoins the same 42-byte sound parameter tail.
        self.caches
            .open_static_sound(
                &mut self.arena,
                &self.installation,
                key,
                path,
                &mut self.cache_memory,
            )
            .map_err(|e| format!("sound {:?}: {e:?}", String::from_utf8_lossy(path)))?;
        let audio = self
            .arena
            .host_sound_backend()
            .map_err(detail)?
            .audio
            .clone();
        let id = self.arena.sound(key).map_err(detail)?.audio_id().clone();
        audio
            .set_sound_kind_from_record(&id, chunk.read_u32().map_err(detail)?)
            .map_err(detail)?;
        let on = chunk.read_bool().map_err(detail)?;
        self.arena
            .set_frame_on(frame, u32::from(on))
            .map_err(detail)?;
        self.arena
            .sound_set_on_single_arg(key, on)
            .map_err(detail)?;
        audio
            .set_sound_range(
                &id,
                [
                    chunk.read_f32().map_err(detail)?,
                    chunk.read_f32().map_err(detail)?,
                    chunk.read_f32().map_err(detail)?,
                    chunk.read_f32().map_err(detail)?,
                ],
            )
            .map_err(detail)?;
        audio
            .set_sound_cone(
                &id,
                [
                    chunk.read_f32().map_err(detail)?,
                    chunk.read_f32().map_err(detail)?,
                ],
            )
            .map_err(detail)?;
        audio
            .set_sound_volume(&id, chunk.read_f32().map_err(detail)?)
            .map_err(detail)?;
        audio
            .set_sound_outside_volume(&id, chunk.read_f32().map_err(detail)?)
            .map_err(detail)?;
        audio
            .set_sound_looping(&id, chunk.read_bool().map_err(detail)?)
            .map_err(detail)?;
        audio
            .set_sound_frequency(&id, chunk.read_f32().map_err(detail)?)
            .map_err(detail)?;
        Ok(())
    }

    fn load_difference_light(
        &mut self,
        scene: SceneKey,
        frame: FrameKey,
        chunk: &mut DiffChunkReader<'_>,
    ) -> Result<(), String> {
        self.arena
            .graph
            .set_light_type(frame, chunk.read_u32().map_err(detail)?)
            .map_err(detail)?;
        self.arena
            .graph
            .set_light_diffuse(frame, chunk.read_vec3().map_err(detail)?)
            .map_err(detail)?;
        self.arena
            .graph
            .set_light_diffuse_power(frame, chunk.read_f32().map_err(detail)?)
            .map_err(detail)?;
        self.arena
            .set_light_on(frame, chunk.read_bool().map_err(detail)?)
            .map_err(detail)?;
        self.arena
            .graph
            .set_light_range(
                frame,
                chunk.read_f32().map_err(detail)?,
                chunk.read_f32().map_err(detail)?,
            )
            .map_err(detail)?;
        self.arena
            .graph
            .set_light_cone(
                frame,
                chunk.read_f32().map_err(detail)?,
                chunk.read_f32().map_err(detail)?,
            )
            .map_err(detail)?;
        self.arena
            .graph
            .set_light_mode(frame, chunk.read_u32().map_err(detail)?)
            .map_err(detail)?;
        let count = chunk.read_u32().map_err(detail)? as usize;
        if count > chunk.size() / 5 {
            return Err("invalid difference light sector count".into());
        }
        for _ in 0..count {
            let name = chunk.read_sector_name().map_err(detail)?;
            if let Some(sector) = self
                .arena
                .scene_find_frame(scene, Some(name), 0x10, MAX_LOOKUP_VISITS)
                .map_err(detail)?
            {
                self.arena
                    .sector_add_light(SectorKey(sector), frame)
                    .map_err(detail)?;
            }
        }
        self.arena.update_frame(frame).map_err(detail)?;
        Ok(())
    }
}
