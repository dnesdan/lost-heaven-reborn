//! Human record dispatch for a live .rep. The recorder owns cursors,
//! clip ids and trajectories. Each actor owns its blend and phase.
#![forbid(unsafe_code)]

use super::visuals::HumanChannels;
use super::{
    normalize_squat, read_quat_wxyz_le, read_u32_le, read_vec3_le, vec3_is_finite, ActorId,
    AnimSetId, AnimationSetKey, CutsceneHost, CutsceneRecorder, FrameKey, LiveCutsceneHostAdapter,
    ModelArena, ModelKey, SQuat, SceneKey, ACTOR_CAR, ACTOR_ENTITY, ACTOR_HUMAN, ACTOR_PLAYER,
    CAR_REC_TYPE_PART,
};
use crate::cutscene_recorder::{CutsceneRecordKey, CutsceneRecords};
use crate::human_actor::{
    HumanPlayRecordBackend, HumanPlayStepBackend, HumanPlaybackTrack, HumanRecord, HumanState,
    HUMAN_REC_ANIM, HUMAN_REC_ANIM_CUTSCENE, HUMAN_REC_ANIM_NO_BLEND, HUMAN_REC_SIZE_PLAIN,
    HUMAN_REC_SIZE_POSED, HUMAN_REC_SIZE_TIMED, HUMAN_REC_TYPE_PLAIN, HUMAN_REC_TYPE_POSED,
    HUMAN_REC_TYPE_TIMED,
};
use crate::mission_load_session::recorded_animation::{RecordedActor, RecordedPlayer};

// mafia-re 2a0d9f5 game/actors/C_human.h:412-464. The anim word follows
// the WXYZ quaternion. The last two fields exist only on the longer keys.
fn decode(key: CutsceneRecordKey<'_>) -> Result<HumanRecord, String> {
    let size = match key.kind {
        HUMAN_REC_TYPE_PLAIN => HUMAN_REC_SIZE_PLAIN,
        HUMAN_REC_TYPE_TIMED => HUMAN_REC_SIZE_TIMED,
        HUMAN_REC_TYPE_POSED => HUMAN_REC_SIZE_POSED,
        other => return Err(format!("invalid human key type {other}")),
    };
    if key.bytes.len() != size {
        return Err(format!(
            "human key type {} has {} bytes, expected {size}",
            key.kind,
            key.bytes.len()
        ));
    }
    let pos = read_vec3_le(key.bytes, 8).ok_or("missing human position")?;
    if !vec3_is_finite(pos) || pos.iter().any(|c| c.abs() > 1.0e7) {
        return Err("invalid human position".into());
    }
    let rot = read_quat_wxyz_le(key.bytes, 0x14)
        .and_then(normalize_squat)
        .ok_or("invalid human rotation")?
        .wxyz;
    Ok(HumanRecord {
        time: key.time,
        rec_type: key.kind,
        pos,
        rot,
        anim: read_u32_le(key.bytes, 0x24).ok_or("missing human animation")?,
        anim_pos: read_u32_le(key.bytes, 0x28).unwrap_or(0),
        pose_pos: read_vec3_le(key.bytes, 0x2c).unwrap_or([0.0; 3]),
    })
}

fn key_at(records: &CutsceneRecords, offset: usize) -> Result<CutsceneRecordKey<'_>, String> {
    let bytes = records
        .block_data
        .get(offset..)
        .ok_or("invalid record offset")?;
    let time = read_u32_le(bytes, 0).ok_or("missing key time")? as i32;
    let kind = read_u32_le(bytes, 4).ok_or("missing key type")? as i32;
    let size = *records
        .record_sizes
        .get(kind as usize)
        .ok_or("invalid record type")?;
    let bytes = bytes.get(..size as usize).ok_or("truncated human key")?;
    Ok(CutsceneRecordKey {
        time,
        kind,
        offset,
        bytes,
    })
}

impl LiveCutsceneHostAdapter<'_> {
    fn is_human_stream(&self, actor: ActorId, recording: &CutsceneRecorder) -> bool {
        // A prop track may address a live entity frame. Its 0x5c payload
        // belongs to C_actor, including its camera flag at byte 0x58.
        let handle = self.actor_records_handle(actor);
        recording.recording.actors.iter().any(|entry| {
            entry.records == handle
                && entry.actor == Some(actor)
                && matches!(entry.actor_type, ACTOR_HUMAN | ACTOR_PLAYER | ACTOR_ENTITY)
        })
    }

    fn is_car_stream(&self, actor: ActorId, recording: &CutsceneRecorder) -> bool {
        let handle = self.actor_records_handle(actor);
        let by_recording = recording.recording.actors.iter().any(|entry| {
            entry.records == handle && entry.actor == Some(actor) && entry.actor_type == ACTOR_CAR
        });
        by_recording
            || self
                .binding(actor)
                .is_some_and(|b| b.actor_type == ACTOR_CAR)
    }

    fn human_error(&mut self, actor: ActorId, offset: usize, error: String) {
        let name = self
            .binding(actor)
            .and_then(|b| b.frame_name.as_deref())
            .unwrap_or("<none>");
        let error = format!("recording human '{name}' ({actor}) key +{offset:#x}: {error}");
        self.host.visuals.error.get_or_insert(error);
    }

    pub(super) fn play_live_key(
        &mut self,
        actor: ActorId,
        recording: &CutsceneRecorder,
        key: CutsceneRecordKey<'_>,
    ) {
        self.tick_scaled_time = Some(recording.scaled_time);
        if key.kind == 0 || !self.is_human_stream(actor, recording) {
            if self.is_car_stream(actor, recording) && key.kind == CAR_REC_TYPE_PART {
                self.apply_car_part_dropout(actor, key.bytes);
            }
            self.actor_play_record_bytes(
                actor,
                recording.scaled_time,
                key.time,
                key.kind,
                key.offset,
                key.bytes,
            );
            return;
        }
        if self.host.visuals.error.is_none() {
            if let Err(error) =
                decode(key).and_then(|rec| self.play_human(actor, recording, rec, None))
            {
                self.human_error(actor, key.offset, error);
            }
        }
    }

    pub(super) fn play_live_step(
        &mut self,
        actor: ActorId,
        dt: u32,
        recording: &CutsceneRecorder,
        records: &CutsceneRecords,
    ) {
        self.tick_scaled_time = Some(recording.scaled_time);
        self.tick_dt_ms = Some(dt);
        if !self.is_human_stream(actor, recording) {
            let is_car = self.is_car_stream(actor, recording);
            self.play_non_human_step(actor, dt, recording, records, is_car);
            return;
        }
        if self.host.visuals.error.is_some() {
            return;
        }
        let Some(cur) = records.cur else { return };
        let result = (|| {
            let key = key_at(records, cur)?;
            if key.kind == 0 {
                return Ok(());
            }
            let rec = decode(key)?;
            // PlayStep only consumes the next transform while interpolating.
            let interpolate =
                recording.scaled_time as i32 > rec.time && rec.anim & HUMAN_REC_ANIM_NO_BLEND == 0;
            let next = match records.next {
                Some(offset) if interpolate && offset != cur => {
                    let key = key_at(records, offset)?;
                    if key.kind == 0 {
                        rec
                    } else {
                        decode(key)?
                    }
                }
                _ => rec,
            };
            self.play_human(actor, recording, rec, Some((dt, next)))
        })();
        if let Err(error) = result {
            self.human_error(actor, cur, error);
        }
    }

    // mafia-re 2a0d9f5 game/mission/C_recorder.cpp:905-930,1670-1675.
    // PlayRecord can run multiple times before a single PlayStep. Reach
    // through the current recorder, whose table may contain holes.
    fn play_human(
        &mut self,
        actor: ActorId,
        recording: &CutsceneRecorder,
        rec: HumanRecord,
        step: Option<(u32, HumanRecord)>,
    ) -> Result<(), String> {
        let (owner, frame) = self
            .binding(actor)
            .and_then(|binding| Some((binding.world_actor?, binding.frame_key?)))
            .ok_or("missing human actor or frame")?;
        let model = self
            .arena
            .model_by_root(frame)
            .map_err(|error| format!("missing human model: {error:?}"))?;
        let world = self.entities.as_mut().ok_or("missing actor world")?;
        let (base, human) = world
            .actors
            .human_animation_owners(owner)
            .map_err(|error| format!("missing human playback owner: {error:?}"))?;
        let reference = self.arena.lookup_reference(frame);
        if base.frame_id() != Some(reference) {
            return Err("human frame no longer belongs to this actor".into());
        }
        let base_frame = human.base_frame().map(|base| FrameKey(base.identity()));
        if base_frame
            .is_some_and(|key| Some(self.arena.lookup_reference(key)) != human.base_frame())
        {
            return Err("stale human base frame".into());
        }
        let index = (rec.anim & HUMAN_REC_ANIM) as i32 - HUMAN_REC_ANIM_CUTSCENE;
        // After RewindActor the first record is also the current record,
        // even before its time. Only PlayRecord attempts to bind the clip.
        // mafia-re 2a0d9f5 game/mission/C_recorder.cpp:885-930.
        let clip = if index >= 0 && step.is_none() {
            let missing = || {
                let name = recording
                    .get_anim_name(index)
                    .unwrap_or_else(|| "<unnamed>".into());
                format!("missing recorded clip {index} '{name}' at {} ms", rec.time)
            };
            let id = recording
                .get_anim_by_index(index)
                .and_then(|anim| anim.anim_set)
                .ok_or_else(missing)?;
            let key = *self.host.anim_id_to_key.get(&id).ok_or_else(missing)?;
            self.arena
                .animation_sets()
                .get(key)
                .map_err(|_| missing())?;
            Some((id, key))
        } else {
            if index < 0
                && (human.animation_machine.owner() != Some(owner)
                    || human.animation_machine.model() != Some(reference))
            {
                return Err("catalog animation machine belongs to another actor or model".into());
            }
            None
        };
        let humans = &mut self.host.visuals.humans;
        let position = match humans
            .iter()
            .position(|entry| entry.actor == owner && entry.model == model)
        {
            Some(position) => position,
            None => {
                humans.push(HumanChannels::acquire(owner, model, self.arena)?);
                humans.len() - 1
            }
        };
        let channels = &mut humans[position];
        if step.is_some() && !channels.current(self.arena) {
            // A newer presentation command now advances this model.
            return Ok(());
        }
        let mut acquired = [None; 2];
        let player = world
            .recording
            .as_mut()
            .ok_or("missing recording animation owners")?
            .player(
                RecordedActor {
                    model,
                    owner,
                    base,
                    scene: self.scene_key,
                    driver: world.driver,
                    resources: world.resources,
                },
                &mut acquired,
                self.arena,
                self.installation,
                self.loading_anim,
                self.pump,
            );
        let mut playback = HumanPlayback {
            player,
            model,
            base_frame,
            scene: self.scene_key,
            recording,
            clip,
            reset: false,
            error: None,
        };
        if let Some((dt, next)) = step {
            human.play_step_keys(dt as i32, rec, next, &mut playback);
        } else {
            human.play_record_key(recording.scaled_time as i32, rec, &mut playback);
        }
        // SetAnimation can fail after acquiring a real set. Retain every
        // acquired identity so partial playback is still releasable.
        let error = playback.error;
        channels.remember(self.arena, acquired, index < 0)?;
        if step.is_none() || acquired.iter().any(Option::is_some) {
            channels.last_motion = Some(human.anim_id());
        }
        if let Some(error) = error {
            return Err(error);
        }
        Ok(())
    }
}

struct HumanPlayback<'a> {
    player: RecordedPlayer<'a>,
    model: ModelKey,
    base_frame: Option<FrameKey>,
    scene: Option<SceneKey>,
    recording: &'a CutsceneRecorder,
    clip: Option<(AnimSetId, AnimationSetKey)>,
    reset: bool,
    error: Option<String>,
}

impl HumanPlayback<'_> {
    fn apply<T>(
        &mut self,
        operation: impl FnOnce(&mut ModelArena, ModelKey) -> Result<T, String>,
    ) -> Option<T> {
        if self.error.is_some() {
            return None;
        }
        match operation(self.player.arena(), self.model) {
            Ok(value) => Some(value),
            Err(error) => {
                self.error = Some(error);
                None
            }
        }
    }

    fn person(&mut self, human: &mut HumanState, start: f32, stance: bool, once: bool) {
        if self.error.is_none() {
            self.error = self
                .player
                .person_anim(human, start, stance, once, self.reset)
                .err();
        }
    }
}

// mafia-re 2a0d9f5 game/actors/C_human.cpp:167-246 (Game.exe 0x56b670).
impl HumanPlayRecordBackend for HumanPlayback<'_> {
    fn anim_machine_reset(&mut self) {
        self.reset = true;
    }

    fn call_person_anim(&mut self, human: &mut HumanState, start: f32, stance: bool, once: bool) {
        self.person(human, start, stance, once);
    }

    fn cutscene_binding(&self, index: usize) -> Option<(u32, bool)> {
        let anim = self.recording.get_anim_by_index(index as i32)?;
        Some((anim.anim_set?, anim.tck.length > 0))
    }

    fn model_set_animation(&mut self, id: u32, channel: u32, blend: f32, looping: bool) {
        let Some((_, key)) = self.clip.filter(|&(validated, _)| validated == id) else {
            self.error = Some(format!("missing recorded animation set {id}"));
            return;
        };
        self.error = self
            .player
            .set_animation(key, channel, blend, looping)
            .err();
    }

    fn model_set_anim_time(&mut self, channel: u32, time_ms: u32) {
        self.apply(|arena, model| {
            arena
                .set_original_model_animation_time(model, channel, time_ms as i32)
                .map_err(|e| format!("SetAnimTime({channel}): {e:?}"))
        });
    }

    fn model_clear_base_interpolators(&mut self, other_channel: u32) {
        self.apply(|arena, model| {
            let controller = arena
                .original_model_controller(model)
                .map_err(|e| format!("GetInterpolators: {e:?}"))?
                .ok_or("missing controller")?;
            // Native initializes i to NumInterpolators() - 1 and then uses
            // while (i--), deliberately excluding the final interpolator.
            let mut selected = Vec::new();
            for &id in controller.active_evaluators().iter().rev().skip(1) {
                let evaluator = controller
                    .evaluator(id)
                    .ok_or("missing active interpolator")?;
                let name = arena
                    .frame_orig_name(evaluator.destination)
                    .map_err(|e| format!("GetOrigName: {e:?}"))?;
                if name == b"base" {
                    selected.push(id);
                }
            }
            let controller = arena
                .original_model_controller_mut(model)
                .map_err(|e| format!("GetInterpolators: {e:?}"))?
                .ok_or("missing controller")?;
            for id in selected {
                controller
                    .disable_evaluator_slot(id, other_channel as usize)
                    .map_err(|e| format!("Disable({other_channel}): {e:?}"))?;
            }
            Ok(())
        });
    }
}

// mafia-re 2a0d9f5 game/actors/C_human.cpp:253-364. Verified the blend
// endpoints, first-step delta, Tick/Update and sector order against Game.exe
// 0x56b8d0..0x56bec0 (REA ev_0e1d754d5fc0 and LLVM). Recorder dispatch at
// game/mission/C_recorder.cpp:905-930, Game.exe 0x599610..0x59a240
// (REA ev_53e5c09384e8 and LLVM).
impl HumanPlayStepBackend for HumanPlayback<'_> {
    fn cutscene_scaled_time(&self) -> i32 {
        self.recording.scaled_time as i32
    }

    fn call_person_anim(&mut self, human: &mut HumanState, start: f32, stance: bool, once: bool) {
        self.person(human, start, stance, once);
    }

    fn cutscene_track(&self, index: usize) -> Option<HumanPlaybackTrack<'_>> {
        let tck = &self.recording.get_anim_by_index(index as i32)?.tck;
        Some(HumanPlaybackTrack {
            length: tck.length,
            key_time: tck.key_time as u32,
            positions: &tck.positions,
            directions: &tck.directions,
            has_directions: tck.has_directions,
        })
    }

    fn model_stop_animation(&mut self, channel: u32) {
        self.apply(|arena, model| {
            arena
                .stop_original_model_animation(model, channel)
                .map_err(|e| format!("StopAnimation({channel}): {e:?}"))
        });
    }

    fn model_set_anim_blend(&mut self, channel: u32, blend: f32) {
        self.apply(|arena, model| {
            arena
                .set_original_model_animation_blend(model, channel, blend)
                .map_err(|e| format!("SetAnimBlend({channel}): {e:?}"))
        });
    }

    fn model_tick(&mut self, human: &mut HumanState, dt_ms: i32) {
        if self.error.is_none() {
            self.error = self.player.tick(human, dt_ms).err();
        }
    }

    fn model_update(&mut self) {
        self.apply(|arena, model| {
            arena
                .update_frame(model.root())
                .map_err(|e| format!("model Update: {e:?}"))
        });
    }

    fn frame_set_pos_rot_update(&mut self, pos: [f32; 3], rot: [f32; 4]) {
        self.apply(|arena, model| {
            let frame = model.root();
            arena
                .set_frame_position(frame, pos)
                .map_err(|e| format!("SetPos: {e:?}"))?;
            arena
                .graph
                .assign_rotation(frame, SQuat { wxyz: rot })
                .map_err(|e| format!("SetRot: {e:?}"))?;
            arena
                .set_frame_on(frame, 1)
                .map_err(|e| format!("SetOn: {e:?}"))?;
            arena
                .update_frame(frame)
                .map_err(|e| format!("frame Update: {e:?}"))
        });
    }

    fn frame_world_pos(&mut self) -> [f32; 3] {
        self.apply(|arena, model| {
            arena
                .frame_world_position(model.root())
                .map_err(|e| format!("GetWorldPos: {e:?}"))
        })
        .unwrap_or_default()
    }

    fn base_frame_world_pos(&mut self) -> Option<[f32; 3]> {
        let frame = self.base_frame?;
        self.apply(|arena, _| {
            arena
                .frame_world_position(frame)
                .map_err(|e| format!("base GetWorldPos: {e:?}"))
        })
    }

    fn scene_set_frame_sector_pos(&mut self, pos: [f32; 3]) {
        let Some(scene) = self.scene else { return };
        self.apply(|arena, model| {
            arena
                .set_frame_sector_pos(scene, model.root(), pos)
                .map_err(|e| format!("SetFrameSectorPos: {e:?}"))
        });
    }
}
