//! Recorder channel bindings and the lifetime of lines handed to the audio host.
#![forbid(unsafe_code)]

use super::{
    decode_arena_frame_name, normalize_squat, normalize_vec3, slerp_squat, vec3_is_finite,
    CutsceneDabingItem, CutsceneGazeTarget, FrameId, FrameKey, LiveCutsceneHostAdapter, ModelArena,
    SQuat, SessionCutsceneHost, ACTOR_ACTOR, ACTOR_ENTITY, ACTOR_HUMAN, ACTOR_PLAYER,
    MAX_PENDING_VOICE_PATHS,
};
use crate::dabing::NUM_DABING_CHANELS;
use crate::frame_lookup::MAX_LOOKUP_VISITS;
use crate::frame_transform::FrameKind;
use crate::game_camera_runtime::ENUMF_ALL;
use crate::runtime_audio::VoiceStop;
use crate::session_vehicle_audio_bridge::speech::{Speaker, SpeechOwner};
use std::collections::{BTreeSet, VecDeque};

/// Bit flags carried in the low bits of `DABING_CUTSCENE_TARGET*` (`g_dabing.h:90-102`).
pub(super) const DABING_TARGET_E: u32 = 0x1;
pub(super) const DABING_TARGET_N: u32 = 0x2;
pub(super) const DABING_CUTSCENE_TARGET_E: u32 = 0xffff_fffd;
pub(super) const DABING_CUTSCENE_TARGET_N: u32 = 0xffff_fffe;
pub(super) const DABING_CUTSCENE_TARGETS: u32 = 0xffff_ffff;

#[derive(Clone, Debug, Default, PartialEq)]
struct Channel {
    speaker: Option<Speaker>,
    playback: Option<VoiceStop>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct PendingLine {
    channel: usize,
    speaker: Option<Speaker>,
    speech: u32,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct RecordingVoices {
    channels: Box<[Channel; NUM_DABING_CHANELS]>,
    // Keep the public path FIFO compatible with path-only callers. Only lines
    // from a recorder hook carry a binding, captured when the line was queued.
    bindings: VecDeque<Option<PendingLine>>,
    unbound: Option<VoiceStop>,
}

fn channel(index: i32) -> Option<usize> {
    usize::try_from(index)
        .ok()
        .filter(|&i| i < NUM_DABING_CHANELS)
}

impl SessionCutsceneHost {
    fn sync_path_bindings(&mut self) {
        if self.voices.bindings.len() != self.pending_voice_paths.len() {
            // A legacy caller changed the public path list directly. Never
            // carry an old speaker over to an unidentified replacement.
            self.voices.bindings.clear();
            self.voices
                .bindings
                .resize(self.pending_voice_paths.len(), None);
        }
    }

    fn enqueue_voice(&mut self, path: String, line: Option<PendingLine>) {
        if path.trim().is_empty() {
            return;
        }
        self.sync_path_bindings();
        while self.pending_voice_paths.len() >= MAX_PENDING_VOICE_PATHS {
            self.pending_voice_paths.pop_front();
            self.voices.bindings.pop_front();
        }
        self.pending_voice_paths.push_back(path);
        self.voices.bindings.push_back(line);
    }

    /// Enqueue an unbound recording voice. A path alone never implies the player.
    pub fn push_voice_path(&mut self, path: String) {
        self.enqueue_voice(path, None);
    }

    /// Pop a path for consumers that do not play through the gameplay bridge.
    pub fn pop_voice_path(&mut self) -> Option<String> {
        self.sync_path_bindings();
        self.voices.bindings.pop_front();
        self.pending_voice_paths.pop_front()
    }

    pub(crate) fn pop_recording_voice(&mut self) -> Option<(String, SpeechOwner, VoiceStop)> {
        self.sync_path_bindings();
        let path = self.pending_voice_paths.pop_front()?;
        let line = self.voices.bindings.pop_front().flatten().filter(|line| {
            path.strip_prefix("sounds/")
                .and_then(|name| name.strip_suffix(".wav"))
                .and_then(|stem| stem.parse::<u32>().ok())
                == Some(line.speech)
        });
        let stop = match line {
            Some(line) => &mut self.voices.channels[line.channel].playback,
            None => &mut self.voices.unbound,
        };
        let owner = SpeechOwner::Recording {
            channel: line.map(|line| line.channel),
            speaker: line.and_then(|line| line.speaker),
        };
        if stop.as_ref().is_some_and(VoiceStop::stopped) {
            *stop = None;
        }
        Some((path, owner, stop.get_or_insert_default().clone()))
    }

    fn stop_channel(&mut self, index: usize) {
        // mafia-re 2a0d9f5 game/ui/g_dabing.cpp:434-445. Only this channel's
        // own voice is stopped. Scene sounds are outside the recording FIFO.
        if let Some(stop) = self.voices.channels[index].playback.take() {
            stop.stop();
        }
        self.sync_path_bindings();
        for i in (0..self.voices.bindings.len()).rev() {
            if self.voices.bindings[i].is_some_and(|line| line.channel == index) {
                self.voices.bindings.remove(i);
                self.pending_voice_paths.remove(i);
            }
        }
    }

    pub(crate) fn stop_recording_voices(&mut self) {
        // Close also releases the voice channels (mafia-re 2a0d9f5
        // game/mission/C_recorder.cpp:1973 and game/ui/g_dabing.cpp:122-151).
        for channel in self.voices.channels.iter_mut() {
            if let Some(stop) = channel.playback.take() {
                stop.stop();
            }
            channel.speaker = None;
        }
        if let Some(stop) = self.voices.unbound.take() {
            stop.stop();
        }
        self.pending_voice_paths.clear();
        self.voices.bindings.clear();
        self.active_gaze_targets.clear();
    }
}

impl LiveCutsceneHostAdapter<'_> {
    fn recording_speaker(&self, name: &str) -> Option<Speaker> {
        let binding = self.binding(self.find_actor_by_frame_name(name)?)?;
        let frame = binding.frame_key?;
        if self.arena.state(frame).ok()?.kind != FrameKind::Model {
            return None;
        }
        match binding.actor_type {
            ACTOR_PLAYER | ACTOR_HUMAN | ACTOR_ENTITY => binding.world_actor.map(Speaker::Human),
            ACTOR_ACTOR => Some(Speaker::Model(self.arena.lookup_reference(frame))),
            _ => None,
        }
    }

    pub(super) fn recording_item(&mut self, item: &CutsceneDabingItem) {
        // mafia-re 2a0d9f5 game/ui/g_dabing.cpp:692-732, g_dabing.h:98-102.
        // Speaker and gaze records are controls, never WAV identifiers.
        let Some(index) = channel(item.chanel) else {
            return;
        };
        match item.speech {
            0 => {}
            1 => {
                if let Some(speaker) = self.recording_speaker(&item.frame_name_str()) {
                    self.host.voices.channels[index].speaker = Some(speaker);
                }
            }
            DABING_CUTSCENE_TARGET_E | DABING_CUTSCENE_TARGET_N | DABING_CUTSCENE_TARGETS => {
                self.link_gaze_targets(index, &item.frame_name_str(), item.speech);
            }
            speech => self.enqueue_speech(item.chanel, speech),
        }
    }

    fn resolve_gaze_target_frame(&self, name: &str) -> Option<FrameKey> {
        if name.is_empty() || name.eq_ignore_ascii_case("<none>") {
            return None;
        }
        if let Some(actor_id) = self.find_actor_by_frame_name(name) {
            if let Some(fk) = self.binding(actor_id).and_then(|b| b.frame_key) {
                if self.arena.frame(fk).is_ok() {
                    return Some(fk);
                }
            }
        }
        if let Some(scene_key) = self.scene_key {
            if let Ok(Some(fk)) = self.arena.scene_find_frame(
                scene_key,
                Some(name.as_bytes()),
                ENUMF_ALL,
                MAX_LOOKUP_VISITS,
            ) {
                return Some(fk);
            }
            if is_camera_target_alias(name) {
                if let Ok(Some(cam_key)) = self.arena.scene_active_camera(scene_key) {
                    return Some(cam_key.frame());
                }
            }
        }
        None
    }

    fn speaker_root_frame(&self, channel_index: usize) -> Option<FrameKey> {
        match self.host.voices.channels[channel_index].speaker? {
            Speaker::Model(frame_ref) => {
                let fk = FrameKey(frame_ref.identity());
                (self.arena.lookup_reference(fk) == frame_ref && self.arena.frame(fk).is_ok())
                    .then_some(fk)
            }
            Speaker::Human(actor_ref) => {
                let world = self.entities.as_ref().map(|e| &*e.actors)?;
                let fref = world.state(actor_ref).ok()?.frame_id()?;
                let fk = FrameKey(fref.identity());
                (self.arena.lookup_reference(fk) == fref && self.arena.frame(fk).is_ok())
                    .then_some(fk)
            }
        }
    }

    fn speaker_native_target_frames(
        &self,
        channel_index: usize,
    ) -> (Option<FrameKey>, Option<FrameKey>) {
        let mut target_n = None;
        let mut target_e = None;
        if let Some(Speaker::Human(actor_ref)) = self.host.voices.channels[channel_index].speaker {
            if let Some(world) = self.entities.as_ref().map(|e| &*e.actors) {
                if let Ok(human) = world.human(actor_ref) {
                    target_n = human
                        .target_n()
                        .map(|r| FrameKey(r.identity()))
                        .filter(|&fk| self.arena.frame(fk).is_ok());
                    target_e = human
                        .target_e()
                        .map(|r| FrameKey(r.identity()))
                        .filter(|&fk| self.arena.frame(fk).is_ok());
                }
            }
        }
        if let Some(root) = self.speaker_root_frame(channel_index) {
            if target_n.is_none() {
                target_n = find_descendant_by_suffix(self.arena, root, &["targetn"]);
            }
            if target_e.is_none() {
                target_e = find_descendant_by_suffix(self.arena, root, &["targete"]);
            }
        }
        (target_n, target_e)
    }

    fn link_gaze_targets(&mut self, index: usize, raw_name: &str, which: u32) {
        let trimmed = raw_name.trim();
        let unlink = trimmed.is_empty() || trimmed.eq_ignore_ascii_case("<none>");
        let target_frame = if unlink {
            None
        } else {
            self.resolve_gaze_target_frame(trimmed)
        };
        let target_name = (!unlink).then(|| trimmed.to_string());

        let (native_n, native_e) = self.speaker_native_target_frames(index);
        if (which & DABING_TARGET_N) != 0 {
            if let Some(tfk) = native_n {
                self.host.save_frame_once(self.arena, tfk);
                let _ = self.arena.set_frame_on(tfk, u32::from(!unlink));
                let _ = self.arena.update_frame(tfk);
            }
        }
        if (which & DABING_TARGET_E) != 0 {
            if let Some(tfk) = native_e {
                self.host.save_frame_once(self.arena, tfk);
                let _ = self.arena.set_frame_on(tfk, u32::from(!unlink));
                let _ = self.arena.update_frame(tfk);
            }
        }

        let entry = self
            .host
            .active_gaze_targets
            .entry(index)
            .or_insert_with(|| CutsceneGazeTarget {
                channel: index,
                target_n_name: None,
                target_e_name: None,
                target_n_frame: None,
                target_e_frame: None,
            });
        if (which & DABING_TARGET_N) != 0 {
            entry.target_n_name = target_name.clone();
            entry.target_n_frame = target_frame;
        }
        if (which & DABING_TARGET_E) != 0 {
            entry.target_e_name = target_name;
            entry.target_e_frame = target_frame;
        }
        if entry.target_n_name.is_none() && entry.target_e_name.is_none() {
            self.host.active_gaze_targets.remove(&index);
            if let Some(speaker_root) = self.speaker_root_frame(index) {
                if let Some(bone_fk) = find_speaker_gaze_bone(self.arena, speaker_root) {
                    if let Some(&(_, _, orig_rot, _, _)) =
                        self.host.saved_frames.iter().find(|&&(k, ..)| k == bone_fk)
                    {
                        if self.arena.frame(bone_fk).is_ok() {
                            let _ = self.arena.graph.assign_rotation(bone_fk, orig_rot);
                            let _ = self.arena.update_frame(bone_fk);
                        }
                    }
                }
            }
        }
    }

    pub(super) fn update_gaze_targets(&mut self, dt_ms: u32) {
        if self.host.active_gaze_targets.is_empty() || dt_ms == 0 {
            return;
        }
        let channels: Vec<CutsceneGazeTarget> =
            self.host.active_gaze_targets.values().cloned().collect();
        let dt_sec = (dt_ms.clamp(1, 250) as f32) * 0.001;
        let blend = (1.0 - (-dt_sec * 10.0).exp()).clamp(0.15, 1.0);

        for link in channels {
            let Some(speaker_root) = self.speaker_root_frame(link.channel) else {
                continue;
            };
            let (native_n, native_e) = self.speaker_native_target_frames(link.channel);
            for (active, tfk) in [
                (link.target_n_name.is_some(), native_n),
                (link.target_e_name.is_some(), native_e),
            ] {
                if active {
                    if let Some(tfk) = tfk {
                        if self.arena.graph.frame_is_on(tfk).unwrap_or(false) {
                            let _ = self.arena.update_frame(tfk);
                        }
                    }
                }
            }

            let target_pos = link
                .target_n_frame
                .or(link.target_e_frame)
                .and_then(|tfk| self.arena.frame_world_position(tfk).ok())
                .filter(|p| vec3_is_finite(*p))
                .or_else(|| {
                    let name = link
                        .target_n_name
                        .as_deref()
                        .or(link.target_e_name.as_deref())?;
                    if is_camera_target_alias(name) {
                        self.host.active_camera_pose.map(|cam| cam.eye)
                    } else {
                        self.resolve_gaze_target_frame(name)
                            .and_then(|tfk| self.arena.frame_world_position(tfk).ok())
                            .filter(|p| vec3_is_finite(*p))
                    }
                });
            let Some(target_pos) = target_pos else {
                continue;
            };

            let Some(bone_fk) = find_speaker_gaze_bone(self.arena, speaker_root) else {
                continue;
            };
            let Ok(bone_pos) = self.arena.frame_world_position(bone_fk) else {
                continue;
            };
            if !vec3_is_finite(bone_pos) {
                continue;
            }
            let Some(world_dir) = normalize_vec3([
                target_pos[0] - bone_pos[0],
                target_pos[1] - bone_pos[1],
                target_pos[2] - bone_pos[2],
            ]) else {
                continue;
            };

            // Transform world gaze direction into the bone parent's local coordinate frame.
            let local_dir = self
                .arena
                .links(bone_fk)
                .ok()
                .and_then(|l| l.parent)
                .and_then(|parent| self.arena.world_matrix(parent).ok())
                .and_then(|pw| {
                    let m = pw.elements;
                    let lx = world_dir[0] * m[0] + world_dir[1] * m[1] + world_dir[2] * m[2];
                    let ly = world_dir[0] * m[4] + world_dir[1] * m[5] + world_dir[2] * m[6];
                    let lz = world_dir[0] * m[8] + world_dir[1] * m[9] + world_dir[2] * m[10];
                    normalize_vec3([lx, ly, lz])
                })
                .unwrap_or(world_dir);

            // Clamp head/neck yaw (~+-60 deg) and pitch (~+-31 deg) to natural human limits.
            let yaw = local_dir[0].atan2(local_dir[2]).clamp(-1.05, 1.05);
            let horiz = local_dir[0].hypot(local_dir[2]).max(1.0e-5);
            let pitch = local_dir[1].atan2(horiz).clamp(-0.55, 0.55);
            let clamped_dir = [
                yaw.sin() * pitch.cos(),
                pitch.sin(),
                yaw.cos() * pitch.cos(),
            ];
            let desired_rot = SQuat::try_make_frame_direction(clamped_dir, 0.0)
                .ok()
                .and_then(|q| normalize_squat(q.wxyz))
                .unwrap_or_else(|| gaze_quat_fallback(yaw, pitch));

            let current_rot = self
                .arena
                .state(bone_fk)
                .ok()
                .and_then(|st| normalize_squat(st.rotation.wxyz))
                .unwrap_or(SQuat {
                    wxyz: [1.0, 0.0, 0.0, 0.0],
                });
            let blended_rot = slerp_squat(current_rot, desired_rot, blend);

            self.host.save_frame_once(self.arena, bone_fk);
            let _ = self.arena.graph.assign_rotation(bone_fk, blended_rot);
            let _ = self.arena.update_frame(bone_fk);
        }
    }

    pub(super) fn stop_speech(&mut self, chanel: i32) {
        if let Some(index) = channel(chanel) {
            self.host.stop_channel(index);
        }
    }

    pub(super) fn set_speech_model(&mut self, chanel: i32, frame: Option<FrameId>) {
        // mafia-re 2a0d9f5 game/mission/C_recorder.cpp:2450-2455.
        let Some(index) = channel(chanel) else { return };
        if let Some(model) = frame.map(FrameKey).filter(|&key| {
            self.arena
                .state(key)
                .is_ok_and(|s| s.kind == FrameKind::Model)
        }) {
            self.host.voices.channels[index].speaker =
                Some(Speaker::Model(self.arena.lookup_reference(model)));
        }
    }

    pub(super) fn enqueue_speech(&mut self, chanel: i32, speech: u32) {
        let Some(index) = channel(chanel) else { return };
        self.host.stop_channel(index);
        if let Some(path) = self.resolve_existing_voice_path(speech) {
            let line = PendingLine {
                channel: index,
                speaker: self.host.voices.channels[index].speaker,
                speech,
            };
            self.host.enqueue_voice(path, Some(line));
        }
    }
}

fn is_camera_target_alias(name: &str) -> bool {
    name.eq_ignore_ascii_case("camera")
        || name.eq_ignore_ascii_case("cam")
        || name.eq_ignore_ascii_case("kamera")
        || name.eq_ignore_ascii_case("main_camera")
}

fn frame_name_suffix(name: &str) -> &str {
    name.rsplit('.').next().unwrap_or(name)
}

fn find_descendant_by_suffix(
    arena: &ModelArena,
    root: FrameKey,
    candidates: &[&str],
) -> Option<FrameKey> {
    let mut visited = BTreeSet::new();
    let mut ordered = Vec::new();
    let mut stack = Vec::new();
    if let Ok(links) = arena.links(root) {
        if let Some(child) = links.child {
            stack.push(child);
        }
    }
    while let Some(fk) = stack.pop() {
        if !visited.insert(fk.0) {
            continue;
        }
        ordered.push(fk);
        if let Ok(links) = arena.links(fk) {
            if let Some(next) = links.next {
                stack.push(next);
            }
            if let Some(child) = links.child {
                stack.push(child);
            }
        }
    }
    for &wanted in candidates {
        for &fk in &ordered {
            if let Some(name) = decode_arena_frame_name(arena, fk) {
                if frame_name_suffix(&name).eq_ignore_ascii_case(wanted) {
                    return Some(fk);
                }
            }
        }
    }
    None
}

fn find_speaker_gaze_bone(arena: &ModelArena, speaker_root: FrameKey) -> Option<FrameKey> {
    find_descendant_by_suffix(arena, speaker_root, &["neck", "head", "krk", "hlava"])
}

fn gaze_quat_fallback(yaw: f32, pitch: f32) -> SQuat {
    let half_p = f64::from(pitch) * 0.5;
    let half_y = -f64::from(yaw) * 0.5;
    let (sp, cp) = half_p.sin_cos();
    let (sy, cy) = half_y.sin_cos();
    // Product q_pitch * q_yaw matching SQuat::try_make_frame_direction.
    let w = (cp * cy) as f32;
    let x = (sp * cy) as f32;
    let y = (cp * sy) as f32;
    let z = (-sp * sy) as f32;
    normalize_squat([w, x, y, z]).unwrap_or(SQuat {
        wxyz: [1.0, 0.0, 0.0, 0.0],
    })
}
